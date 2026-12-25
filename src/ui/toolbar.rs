//! The toolbar: import and search on the left, one "篩選" popover in the middle,
//! sort, view and settings on the right, and a row of the conditions in effect.

use super::*;
use crate::grouping::GroupBy;
use crate::model::Item;
use std::collections::HashMap;

/// Colours offered in the filter popover: the common hues and the neutrals.
const SWATCHES: [[u8; 3]; 12] = [
    [230, 60, 60],
    [245, 140, 40],
    [240, 210, 50],
    [90, 190, 80],
    [60, 190, 190],
    [60, 120, 230],
    [140, 80, 210],
    [235, 110, 170],
    [140, 90, 50],
    [245, 245, 245],
    [128, 128, 128],
    [20, 20, 20],
];

/// Formats in the library, grouped by kind, with how many items have each.
pub type FormatGroups = Vec<(MediaKind, Vec<(String, usize)>)>;

pub fn format_groups<'a>(items: impl Iterator<Item = &'a Item>) -> FormatGroups {
    let mut counts: HashMap<(MediaKind, String), usize> = HashMap::new();
    for it in items.filter(|it| !it.deleted) {
        *counts.entry((it.kind, it.ext.clone())).or_default() += 1;
    }
    MediaKind::ALL
        .iter()
        .map(|k| {
            let mut exts: Vec<(String, usize)> = counts.iter().filter(|((kind, _), _)| kind == k).map(|((_, e), n)| (e.clone(), *n)).collect();
            exts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            (*k, exts)
        })
        .filter(|(_, exts)| !exts.is_empty())
        .collect()
}

/// Most recent searches kept.
const RECENT_SEARCHES: usize = 10;
const PINNED_SEARCHES: usize = 30;

/// Minimum and maximum width of the toolbar search box.
const SEARCH_MIN_W: f32 = 150.0;
const SEARCH_MAX_W: f32 = 400.0;

impl App {
    /// Puts a search at the top of the recent list (pinned ones stay where they are).
    pub fn remember_search(&mut self, q: &str) {
        let q = q.trim();
        if q.is_empty() || self.config.pinned_searches.iter().any(|p| p == q) {
            return;
        }
        if self.config.recent_searches.first().is_some_and(|r| r == q) {
            return;
        }
        let recent = &mut self.config.recent_searches;
        // Typing on after a pause: the longer search replaces the last.
        if recent.first().is_some_and(|r| q.starts_with(r.as_str())) {
            recent.remove(0);
        }
        recent.retain(|r| r != q);
        recent.insert(0, q.to_string());
        recent.truncate(RECENT_SEARCHES);
        self.config.save();
    }

    /// Below the search box while it has focus: pinned and recent searches,
    /// those containing what is typed when it is not one of them.
    fn search_suggestions(&mut self, ui: &mut Ui, search: &egui::Response) {
        let id = ui.make_persistent_id("search-suggestions");
        let has_any = !self.config.recent_searches.is_empty() || !self.config.pinned_searches.is_empty();
        if has_any && (search.gained_focus() || search.clicked() || (search.changed() && search.has_focus())) {
            ui.memory_mut(|m| m.open_popup(id));
        }
        if !ui.memory(|m| m.is_popup_open(id)) {
            return;
        }
        let typed = self.search.trim().to_lowercase();
        let wanted = |s: &String| typed.is_empty() || s.to_lowercase().contains(&typed) && s.to_lowercase() != typed;
        let pinned: Vec<String> = self.config.pinned_searches.iter().filter(|s| wanted(s)).cloned().collect();
        let recent: Vec<String> = self.config.recent_searches.iter().filter(|s| wanted(s)).cloned().collect();
        if pinned.is_empty() && recent.is_empty() {
            // Closed, not left open with nothing drawn: an open popup takes Esc and
            // the next click. Typing opens it again.
            ui.memory_mut(|m| m.close_popup());
            return;
        }
        enum Do {
            Use(String),
            Pin(String),
            Unpin(String),
            Forget(String),
            Save(String),
        }
        let mut action = None;
        egui::popup::popup_below_widget(ui, id, search, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_min_width(search.rect.width().max(260.0));
            let row = |ui: &mut Ui, q: &String, pinned: bool, action: &mut Option<Do>| {
                ui.horizontal(|ui| {
                    let star = if pinned { "★" } else { "☆" };
                    let tip = if pinned { t!("取消釘選") } else { t!("釘選，一直留在清單上") };
                    if ui.add(egui::Button::new(star).frame(false)).on_hover_text(tip).clicked() {
                        *action = Some(if pinned { Do::Unpin(q.clone()) } else { Do::Pin(q.clone()) });
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pinned {
                            if ui.small_button("✨").on_hover_text(t!("存成智慧資料夾")).clicked() {
                                *action = Some(Do::Save(q.clone()));
                            }
                        } else if ui.small_button("✖").on_hover_text(t!("從最近搜尋移除")).clicked() {
                            *action = Some(Do::Forget(q.clone()));
                        }
                        let w = ui.available_width();
                        let r = ui.add_sized([w, 18.0], egui::Button::new(RichText::new(q)).frame(false).truncate());
                        if r.clicked() {
                            *action = Some(Do::Use(q.clone()));
                        }
                    });
                });
            };
            if !pinned.is_empty() {
                ui.label(RichText::new(t!("釘選的搜尋")).small().weak());
                for q in &pinned {
                    row(ui, q, true, &mut action);
                }
            }
            if !recent.is_empty() {
                if !pinned.is_empty() {
                    ui.separator();
                }
                ui.label(RichText::new(t!("最近搜尋")).small().weak());
                for q in &recent {
                    row(ui, q, false, &mut action);
                }
            }
        });
        let Some(action) = action else { return };
        let c = &mut self.config;
        match action {
            Do::Use(q) => {
                self.search = q.clone();
                ui.memory_mut(|m| m.close_popup());
                self.remember_search(&q);
                return;
            }
            Do::Pin(q) => {
                c.recent_searches.retain(|r| *r != q);
                if !c.pinned_searches.contains(&q) {
                    c.pinned_searches.push(q);
                    c.pinned_searches.truncate(PINNED_SEARCHES);
                }
            }
            Do::Unpin(q) => {
                c.pinned_searches.retain(|p| *p != q);
                c.recent_searches.insert(0, q);
                c.recent_searches.truncate(RECENT_SEARCHES);
            }
            Do::Forget(q) => c.recent_searches.retain(|r| *r != q),
            Do::Save(q) => {
                self.search = q;
                ui.memory_mut(|m| m.close_popup());
                self.act(Action::NewSmartIn { parent: None, group: false });
                return;
            }
        }
        self.config.save();
        // Keep the list open after pinning or removing.
        ui.memory_mut(|m| m.open_popup(id));
    }

    /// Conditions set in the filter popover (formats, rating, orientation, custom field, colour).
    pub fn filter_count(&self) -> usize {
        usize::from(!self.ext_filter.is_empty())
            + usize::from(self.min_rating > 0)
            + usize::from(self.color_filter.is_some())
            + usize::from(self.orientation_filter.is_some())
            + usize::from(self.field_filter.is_some())
    }

    /// Whether any filter cleared by "全部清除" is active (tags, formats, rating, orientation, custom field, colour).
    pub fn has_filters(&self) -> bool {
        !self.tag_filter.is_empty() || self.filter_count() > 0
    }

    pub fn clear_filters(&mut self) {
        self.tag_filter.clear();
        self.ext_filter.clear();
        self.min_rating = 0;
        self.color_filter = None;
        self.orientation_filter = None;
        self.field_filter = None;
    }

    /// The formats list, rebuilt only when the library changes.
    fn cached_formats(&self) -> FormatGroups {
        let Some(lib) = &self.lib else { return Vec::new() };
        let mut cache = self.format_cache.borrow_mut();
        if cache.0 != Some(lib.revision) {
            *cache = (Some(lib.revision), format_groups(lib.items.values()));
        }
        cache.1.clone()
    }

    /// Width of the search box from the remaining horizontal space and the
    /// measured widths of the controls that follow it.
    fn search_box_width(&self, avail: f32, one_row: bool) -> f32 {
        let reserve = if one_row {
            self.toolbar_after_search_w + self.toolbar_w.1 + 24.0
        } else {
            self.toolbar_after_search_w + 8.0
        };
        (avail - reserve).clamp(SEARCH_MIN_W, SEARCH_MAX_W)
    }

    pub(super) fn toolbar_left(&mut self, ui: &mut Ui, ctx: &egui::Context, one_row: bool) -> Option<f32> {
        let start = ui.cursor().min;
        // Primary action styling for Import so it stands out from secondary controls.
        let t = tokens();
        ui.scope(|ui| {
            let w = &mut ui.style_mut().visuals.widgets;
            w.inactive.weak_bg_fill = t.accent_soft;
            w.inactive.bg_fill = t.accent_soft;
            w.inactive.bg_stroke = Stroke::new(1.0_f32, accent().gamma_multiply(0.55));
            w.hovered.weak_bg_fill = t.accent_soft;
            w.hovered.bg_fill = t.accent_soft;
            w.hovered.bg_stroke = Stroke::new(1.2_f32, accent());
            ui.menu_button(RichText::new(t!("＋ 匯入")).strong().color(accent()), |ui| {
                if ui.button(t!("匯入檔案…")).clicked() {
                    self.act(Action::ImportFiles);
                    ui.close_menu();
                }
                if ui.button(t!("匯入資料夾…")).clicked() {
                    self.act(Action::ImportFolder);
                    ui.close_menu();
                }
                if ui.button(t!("從網址下載（yt-dlp）…")).clicked() {
                    self.act(Action::OpenYtdlp);
                    ui.close_menu();
                }
                ui.separator();
                ui.label(RichText::new(t!("也可以直接把檔案拖進視窗")).small().weak());
            });
        });

        // Undo / Redo sits in its own framed group beside Import, clearly separated
        // from view-history Back/Forward in the sidebar header.
        egui::Frame::none()
            .fill(t.bg_elevated)
            .stroke(Stroke::new(1.0_f32, t.separator))
            .rounding(t.rounding)
            .inner_margin(egui::Margin::symmetric(4.0, 1.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if ui
                    .add_enabled(self.can_undo(), egui::Button::new("↩").frame(false))
                    .on_hover_text(self.undo_tip())
                    .on_disabled_hover_text(t!("沒有可以復原的操作（Ctrl+Z）"))
                    .clicked()
                {
                    self.act(Action::Undo);
                }
                if ui
                    .add_enabled(self.can_redo(), egui::Button::new("↪").frame(false))
                    .on_hover_text(self.redo_tip())
                    .on_disabled_hover_text(t!("沒有可以重做的操作（Ctrl+Y）"))
                    .clicked()
                {
                    self.act(Action::Redo);
                }
            });
        ui.separator();

        let search_w = self.search_box_width(ui.available_width(), one_row);
        let search = ui
            .scope(|ui| {
                let active_stroke = Stroke::new(1.5_f32, accent());
                ui.style_mut().visuals.selection.stroke = active_stroke;
                if !self.search.is_empty() {
                    ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, accent().gamma_multiply(0.65));
                } else {
                    ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.separator);
                }
                ui.add(
                    TextEdit::singleline(&mut self.search)
                        .hint_text(t!("🔍 搜尋名稱、標籤、字幕…（如 ext:png rating:4）"))
                        .desired_width(search_w),
                )
            })
            .inner;
        let search_rect_w = search.rect.width();
        let search = if search.has_focus() {
            search
        } else {
            search.on_hover_ui(|ui| {
                ui.label(RichText::new(t!("搜尋語法")).strong());
                super::shortcuts::search_syntax_table(ui);
            })
        };
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::F)) || std::mem::take(&mut self.focus_search) {
            search.request_focus();
            // Select what is there, so typing starts a new search.
            if let Some(mut state) = egui::TextEdit::load_state(ctx, search.id) {
                let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(self.search.chars().count()));
                state.cursor.set_char_range(Some(all));
                state.store(ctx, search.id);
            }
        }
        self.search_suggestions(ui, &search);
        if search.lost_focus() {
            let q = self.search.clone();
            self.remember_search(&q);
            if self.summoned && ctx.input(|i| i.key_pressed(Key::Enter)) {
                self.copy_search_result(ctx);
            } else if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.send_back(ctx);
            }
        }
        let after_start = ui.cursor().min;
        if !self.search.is_empty() && ui.small_button("✖").on_hover_text(t!("清除搜尋")).clicked() {
            self.search.clear();
        }
        let syntax_btn = ui
            .add(egui::Button::new(RichText::new("?").small().color(if self.syntax_open { accent() } else { tokens().text_muted })))
            .on_hover_text(t!("搜尋語法速查（點擊快速套用）"));
        if syntax_btn.clicked() {
            self.syntax_open = !self.syntax_open;
            if self.syntax_open {
                self.filter_open = false;
            }
        }
        if self.syntax_open {
            self.syntax_popover(ctx, syntax_btn.rect);
        }
        if toggle_pill(ui, self.config.search_all, t!("搜尋全部")).on_hover_text(t!("開啟：搜尋時不限目前選的資料夾和標籤\n關閉：只搜尋目前選的範圍")).clicked() {
            self.config.search_all = !self.config.search_all;
            self.config.save();
        }

        ui.separator();
        let n = self.filter_count();
        let label = if n == 0 { t!("篩選 ▼").to_string() } else { t!("篩選 ({n}) ▼", n) };
        let text = if n == 0 { RichText::new(label) } else { RichText::new(label).color(accent()) };
        let button = ui.button(text).on_hover_text(t!("格式、評分、顏色"));
        if button.clicked() {
            self.filter_open = !self.filter_open;
            if self.filter_open {
                self.syntax_open = false;
            }
        }
        if self.filter_open {
            self.filter_popover(ctx, button.rect);
        }
        let end = ui.cursor().min;
        if (end.y - after_start.y).abs() <= 1.0 {
            self.toolbar_after_search_w = (end.x - after_start.x).max(0.0);
        }
        if (end.y - start.y).abs() <= 1.0 {
            Some(((end.x - start.x) - search_rect_w + SEARCH_MIN_W).max(0.0))
        } else {
            None
        }
    }

    /// Clickable search-syntax quick reference below the `?` button.
    fn syntax_popover(&mut self, ctx: &egui::Context, anchor: Rect) {
        let mut insert: Option<&'static str> = None;
        let area = egui::Area::new(egui::Id::new("syntax-popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom() + vec2(0.0, 4.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(420.0);
                    ui.label(RichText::new(t!("常用搜尋語法（點一下加入搜尋欄）")).strong());
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for token in ["ext:mp4", "ext:png", "rating:4", "dur>10m", "w>=1920", t!("-草稿"), t!("貓 OR 狗")] {
                            if ui.add(egui::Button::new(RichText::new(token).small().monospace().color(accent()))).clicked() {
                                insert = Some(token);
                            }
                        }
                    });
                    ui.separator();
                    super::shortcuts::search_syntax_table(ui);
                });
            });
        if let Some(tok) = insert {
            if !self.search.is_empty() && !self.search.ends_with(' ') {
                self.search.push(' ');
            }
            self.search.push_str(tok);
            self.syntax_open = false;
            return;
        }
        let clicked_out = ctx.input(|i| i.pointer.any_pressed())
            && !ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| area.response.rect.contains(p) || anchor.contains(p));
        let escaped = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        if clicked_out || escaped {
            self.syntax_open = false;
        }
    }

    /// The popover under "篩選": formats grouped by kind, rating, colour, save.
    fn filter_popover(&mut self, ctx: &egui::Context, anchor: Rect) {
        let groups = self.cached_formats();
        let area = egui::Area::new(egui::Id::new("filter-popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom() + vec2(0.0, 4.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(440.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t!("格式")).strong());
                        if !self.ext_filter.is_empty() && ui.small_button(t!("清除")).clicked() {
                            self.ext_filter.clear();
                        }
                    });
                    if groups.is_empty() {
                        ui.label(RichText::new(t!("資源庫是空的")).weak());
                    }
                    for (kind, exts) in &groups {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("{} {}", kind.icon(), kind.label())).weak());
                            for (ext, count) in exts {
                                let mut on = self.ext_filter.contains(ext);
                                if ui.toggle_value(&mut on, ext.to_uppercase()).on_hover_text(t!("{count} 個", count)).changed() {
                                    if on {
                                        self.ext_filter.push(ext.clone());
                                        self.ext_filter.sort();
                                    } else {
                                        self.ext_filter.retain(|e| e != ext);
                                    }
                                }
                            }
                        });
                    }
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t!("評分")).strong());
                        for r in 0..=5u8 {
                            let text = if r == 0 { t!("不限").to_string() } else { format!("★{r}+") };
                            ui.selectable_value(&mut self.min_rating, r, text);
                        }
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t!("方向")).strong());
                        ui.selectable_value(&mut self.orientation_filter, None, t!("不限"));
                        for ori in crate::model::Orientation::ALL {
                            ui.selectable_value(&mut self.orientation_filter, Some(ori), ori.label());
                        }
                    });
                    let defined_fields: Vec<String> = self.lib.as_ref().map(|l| l.meta.fields.clone()).unwrap_or_default();
                    if !defined_fields.is_empty() {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t!("自訂欄位")).strong());
                            if self.field_filter.is_some() && ui.small_button(t!("清除")).clicked() {
                                self.field_filter = None;
                            }
                        });
                        if self.field_filter_draft.0.is_empty() || !defined_fields.contains(&self.field_filter_draft.0) {
                            self.field_filter_draft.0 = defined_fields[0].clone();
                        }
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("filter-custom-field")
                                .selected_text(&self.field_filter_draft.0)
                                .width(110.0)
                                .show_ui(ui, |ui| {
                                    for name in &defined_fields {
                                        ui.selectable_value(&mut self.field_filter_draft.0, name.clone(), name);
                                    }
                                });
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.field_filter_draft.1)
                                    .desired_width(150.0)
                                    .hint_text(t!("含此欄位或符合值…")),
                            );
                            let apply = ui.button(t!("套用")).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                            if apply && !self.field_filter_draft.0.is_empty() {
                                self.field_filter = Some((self.field_filter_draft.0.clone(), self.field_filter_draft.1.trim().to_string()));
                            }
                        });
                    }
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t!("顏色")).strong());
                        if self.color_filter.is_some() && ui.small_button(t!("清除")).clicked() {
                            self.color_filter = None;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for c in SWATCHES {
                            let chosen = self.color_filter == Some(c);
                            if swatch(ui, c, chosen).clicked() {
                                self.color_filter = if chosen { None } else { Some(c) };
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        let draft = self.color_draft.get_or_insert(self.color_filter.unwrap_or([230, 60, 60]));
                        ui.label(t!("自訂"));
                        egui::color_picker::color_edit_button_srgb(ui, draft);
                        if ui.button(t!("套用")).clicked() {
                            self.color_filter = Some(*draft);
                        }
                        let picked = self.lib.as_ref().and_then(|lib| {
                            let id = self.selected_ids().into_iter().next()?;
                            let it = lib.items.get(&id)?;
                            it.palette.iter().max_by(|a, b| a.ratio.total_cmp(&b.ratio)).map(|p| p.rgb)
                        });
                        if ui
                            .add_enabled(picked.is_some(), egui::Button::new(t!("從選取的素材取色")))
                            .on_hover_text(t!("用選取素材的主要顏色篩選"))
                            .on_disabled_hover_text(t!("先選取一個素材"))
                            .clicked()
                        {
                            self.color_filter = picked;
                            self.color_draft = picked;
                        }
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        let any = !self.current_filter().is_empty();
                        if ui.add_enabled(any, egui::Button::new(t!("✨ 儲存成智慧資料夾"))).on_hover_text(t!("把目前的搜尋與篩選存成智慧資料夾")).clicked() {
                            self.act(Action::SaveSmartFolder);
                            self.filter_open = false;
                        }
                        if self.has_filters() && ui.button(t!("全部清除")).clicked() {
                            self.clear_filters();
                        }
                    });
                });
            });
        // Closes on a click elsewhere or Esc; the colour picker's own popup counts as inside.
        let picker_open = ctx.memory(|m| m.any_popup_open());
        let clicked_out = ctx.input(|i| i.pointer.any_pressed())
            && !ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| area.response.rect.contains(p) || anchor.contains(p))
            && !picker_open;
        let escaped = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        if clicked_out || escaped {
            self.filter_open = false;
        }
    }

    /// Styled filter chips bar for every condition in effect, each with ✖, then "全部清除".
    pub(super) fn condition_row(&mut self, ui: &mut Ui) {
        // Only while it changes the results: a search is typed.
        let everywhere = self.searching_everywhere();
        if self.tag_filter.is_empty() && self.filter_count() == 0 && !everywhere {
            return;
        }
        ui.add_space(2.0);
        egui::Frame::none()
            .fill(tokens().bg_faint)
            .rounding(rounding())
            .inner_margin(egui::Margin::symmetric(8.0, 4.0))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t!("篩選條件：")).small().weak());
                    let mut remove_tag = None;
                    for t in &self.tag_filter {
                        if accent_chip(ui, &format!("#{t}")) {
                            remove_tag = Some(t.clone());
                        }
                    }
                    if let Some(t) = remove_tag {
                        self.act(Action::ToggleTagFilter(t));
                    }
                    let mut remove_ext = None;
                    for e in &self.ext_filter {
                        if accent_chip(ui, &format!("ext:{}", e.to_lowercase())) {
                            remove_ext = Some(e.clone());
                        }
                    }
                    if let Some(e) = remove_ext {
                        self.ext_filter.retain(|x| *x != e);
                    }
                    if self.min_rating > 0 && accent_chip(ui, &t!("★{min_rating} 以上", min_rating = self.min_rating)) {
                        self.min_rating = 0;
                    }
                    if let Some(ori) = self.orientation_filter {
                        if accent_chip(ui, ori.label()) {
                            self.orientation_filter = None;
                        }
                    }
                    if let Some((k, v)) = self.field_filter.clone() {
                        let label = if v.is_empty() { format!("{k}:*") } else { format!("{k}:{v}") };
                        if accent_chip(ui, &label) {
                            self.field_filter = None;
                        }
                    }
                    if let Some(c) = self.color_filter {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        ui.painter().rect_filled(r, 3.0, Color32::from_rgb(c[0], c[1], c[2]));
                        // An edge, so white reads on the light theme and black on the dark.
                        ui.painter().rect_stroke(r, 3.0, Stroke::new(1.0_f32, tokens().outline));
                        if accent_chip(ui, t!("顏色")) {
                            self.color_filter = None;
                        }
                    }
                    if everywhere && accent_chip(ui, t!("搜尋全部")) {
                        self.config.search_all = false;
                        self.config.save();
                    }
                    if self.has_filters() && ui.small_button(t!("全部清除")).clicked() {
                        self.clear_filters();
                    }
                });
            });
    }

    /// Right to left: settings, thumbnail size, view mode, sort.
    pub(super) fn toolbar_right(&mut self, ui: &mut Ui) {
        if ui.button("⚙").on_hover_text(t!("設定")).clicked() {
            self.act(Action::OpenSettings);
        }
        ui.separator();
        // Quick global volume & mute control synced across both hover preview and viewer player.
        {
            let prev_w = ui.spacing().slider_width;
            ui.spacing_mut().slider_width = 64.0;
            let mut vol = self.config.effective_volume();
            let pct = (vol * 100.0).round() as u32;
            let vol_slider = ui
                .add(egui::Slider::new(&mut vol, 0.0..=1.0).show_value(false))
                .on_hover_text(t!("預覽音量：{pct}%（避免游標移過音效時太大聲）", pct));
            if vol_slider.changed() {
                self.config.volume = vol;
                self.config.muted = vol <= 0.001;
                self.apply_volume();
            }
            if vol_slider.drag_stopped() || (vol_slider.changed() && !vol_slider.dragged()) {
                self.config.save();
            }
            ui.spacing_mut().slider_width = prev_w;

            let muted = self.config.muted || self.config.volume <= 0.001;
            let icon = if muted {
                "🔇"
            } else if self.config.volume <= 0.5 {
                "🔉"
            } else {
                "🔊"
            };
            let mute_tip = if muted {
                t!("已全域靜音（點擊恢復 {pct}% 音量）", pct = (self.config.volume.max(0.5) * 100.0).round() as u32)
            } else {
                t!("預覽與播放器音量 {pct}%（點擊全域靜音）", pct = (self.config.volume * 100.0).round() as u32)
            };
            if ui.selectable_label(!muted, icon).on_hover_text(mute_tip).clicked() {
                if muted {
                    self.config.muted = false;
                    if self.config.volume <= 0.001 {
                        self.config.volume = 0.5;
                    }
                } else {
                    self.config.muted = true;
                }
                self.apply_volume();
                self.config.save();
            }
        }
        ui.separator();
        // Greyed out rather than gone in the list, so the view buttons beside it
        // stay where they are when switching.
        ui.spacing_mut().slider_width = 90.0;
        let list = self.config.view_mode == ViewMode::List;
        let slider = egui::Slider::new(&mut self.config.thumb_size, crate::config::THUMB_SIZES).show_value(false);
        let thumb_resp = ui
            .add_enabled(!list, slider)
            .on_hover_text(t!("縮圖大小（Ctrl+滾輪）"))
            .on_disabled_hover_text(t!("清單檢視沒有縮圖大小"));
        if thumb_resp.drag_stopped() || (thumb_resp.changed() && !thumb_resp.dragged()) {
            self.config.save();
        }
        let t = tokens();
        egui::Frame::none()
            .fill(t.bg_sunken)
            .stroke(Stroke::new(1.0_f32, t.separator))
            .rounding(rounding())
            .inner_margin(egui::Margin::same(2.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (mode, label, tip) in [
                    (ViewMode::List, t!("清單"), t!("詳細清單，可點欄位排序")),
                    (ViewMode::Justified, t!("比例"), t!("依圖片比例排列")),
                    (ViewMode::Grid, t!("格狀"), t!("固定大小的格子")),
                ] {
                    let active = self.config.view_mode == mode;
                    let text = if active {
                        RichText::new(label).strong().color(accent())
                    } else {
                        RichText::new(label).color(t.text_muted)
                    };
                    let btn = egui::Button::new(text)
                        .fill(if active { t.bg_elevated } else { Color32::TRANSPARENT })
                        .stroke(if active {
                            Stroke::new(1.0_f32, accent().gamma_multiply(0.45))
                        } else {
                            Stroke::NONE
                        })
                        .rounding((rounding() - 1.0).max(2.0));
                    if ui.add(btn).on_hover_text(tip).clicked() {
                        self.config.view_mode = mode;
                        self.config.save();
                    }
                }
            });
        if !list {
            let clean = !self.config.show_card_overlays;
            if ui
                .selectable_label(clean, "▣")
                .on_hover_text(t!("極簡看圖模式（隱藏縮圖上的檔名與標籤膠囊）"))
                .clicked()
            {
                self.config.show_card_overlays = !self.config.show_card_overlays;
                self.config.save();
            }
        }
        ui.separator();
        let arrow = if self.sort_desc { "⬇" } else { "⬆" };
        let grouped = match self.config.group_by {
            GroupBy::None => String::new(),
            by => t!("・依{label}分組", label = by.label()),
        };
        ui.menu_button(format!("{} {arrow}{grouped}", self.sort.label()), |ui| {
            for key in SortKey::ALL {
                if ui.selectable_label(self.sort == key, key.label()).clicked() {
                    self.sort = key;
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.selectable_label(!self.sort_desc, t!("⬆ 遞增")).clicked() {
                self.sort_desc = false;
                ui.close_menu();
            }
            if ui.selectable_label(self.sort_desc, t!("⬇ 遞減")).clicked() {
                self.sort_desc = true;
                ui.close_menu();
            }
            ui.separator();
            ui.label(RichText::new(t!("分組")).weak());
            for by in GroupBy::ALL {
                if ui.selectable_label(self.config.group_by == by, by.label()).clicked() {
                    self.config.group_by = by;
                    self.config.save();
                    ui.close_menu();
                }
            }
        })
        .response
        .on_hover_text(t!("排序與分組"));
        if self.view == View::Trash {
            ui.separator();
            if ui.button(t!("🗑 清空垃圾桶")).clicked() {
                self.act(Action::ConfirmEmptyTrash);
            }
        }
    }
}

fn swatch(ui: &mut Ui, c: [u8; 3], chosen: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(r.shrink(2.0), 4.0, Color32::from_rgb(c[0], c[1], c[2]));
    let stroke = if chosen {
        Stroke::new(2.0_f32, accent())
    } else if resp.hovered() {
        Stroke::new(1.0_f32, tokens().text_muted)
    } else {
        Stroke::new(1.0_f32, tokens().outline)
    };
    painter.rect_stroke(r.shrink(1.0), 5.0, stroke);
    resp.on_hover_text(t!("依這個顏色篩選"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_suggestions_with_nothing_to_show_are_closed_not_hidden() {
        let ctx = egui::Context::default();
        let mut app = crate::app::App::with_config(&ctx, crate::config::Config::default());
        app.config.recent_searches = vec!["貓".into()];
        app.search = "狗".into();
        let mut text = String::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let resp = ui.text_edit_singleline(&mut text);
                let id = ui.make_persistent_id("search-suggestions");
                ui.memory_mut(|m| m.open_popup(id));
                app.search_suggestions(ui, &resp);
            });
        });
        assert!(!ctx.memory(|m| m.any_popup_open()), "an empty popup is still open");
    }

    #[test]
    fn formats_are_grouped_by_kind_most_used_first() {
        let item = |id: &str, ext: &str, kind: &str, deleted: bool| -> Item {
            serde_json::from_value(serde_json::json!({
                "id": id, "name": id, "file_name": format!("{id}.{ext}"), "ext": ext, "kind": kind, "size": 1,
                "width": 1, "height": 1, "added_at": 0, "modified_at": 0, "deleted": deleted
            }))
            .unwrap()
        };
        let items = [
            item("a", "png", "image", false),
            item("b", "jpg", "image", false),
            item("c", "jpg", "image", false),
            item("d", "mp4", "video", false),
            item("e", "mkv", "video", true),
        ];
        let groups = format_groups(items.iter());
        assert_eq!(
            groups,
            vec![
                (MediaKind::Image, vec![("jpg".to_string(), 2), ("png".to_string(), 1)]),
                (MediaKind::Video, vec![("mp4".to_string(), 1)]),
            ],
            "the trash does not count"
        );
    }

    #[test]
    fn search_box_width_adapts_to_measured_toolbar_controls() {
        let ctx = egui::Context::default();
        let mut app = crate::app::App::with_config(&ctx, crate::config::Config::default());
        let run = |app: &mut crate::app::App, width: f32| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 600.0))),
                ..Default::default()
            };
            let mut panel_h = 0.0;
            let _ = ctx.run(input, |ctx| {
                app.top_bar(ctx);
                panel_h = ctx.available_rect().top();
            });
            panel_h
        };
        // Settle the measured widths in View::All.
        for _ in 0..4 {
            run(&mut app, 1000.0);
        }
        let all_right = app.toolbar_w.1;
        let all_after = app.toolbar_after_search_w;
        assert!(all_right > 100.0 && all_right < 600.0, "right toolbar width should be measured, got {all_right}");
        assert!(all_after > 50.0 && all_after < 400.0, "after-search width should be measured, got {all_after}");
        let all_search_w = app.search_box_width(850.0, true);

        // Switching to Trash adds the "清空垃圾桶" button to the right group,
        // increasing the measured right width so the search box yields room.
        app.view = View::Trash;
        for _ in 0..4 {
            run(&mut app, 1000.0);
        }
        assert!(
            app.toolbar_w.1 > all_right + 20.0,
            "trash view should increase measured right width: {all_right} -> {}",
            app.toolbar_w.1
        );
        let trash_search_w = app.search_box_width(850.0, true);
        assert!(
            trash_search_w < all_search_w - 20.0,
            "search box should shrink when right controls grow: {all_search_w} -> {trash_search_w}"
        );
        // When the toolbar splits into two rows, the right group is on row 2,
        // so the search box only reserves space for the controls after it.
        let two_row_search_w = app.search_box_width(500.0, false);
        assert!(
            two_row_search_w > app.search_box_width(500.0, true),
            "two-row mode should not subtract the right toolbar width"
        );
    }

    #[test]
    fn filter_popover_clear_all_clears_tags_like_condition_row() {
        let ctx = egui::Context::default();
        let mut app = crate::app::App::with_config(&ctx, crate::config::Config::default());
        app.tag_filter = vec!["貓".into()];
        app.ext_filter = vec!["png".into()];
        app.min_rating = 4;
        app.color_filter = Some([230, 60, 60]);
        app.filter_open = true;
        let anchor = Rect::from_min_size(pos2(100.0, 20.0), vec2(80.0, 24.0));
        let mut clear_pos = None;
        let frame = |ctx: &egui::Context, app: &mut crate::app::App, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0))),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                app.filter_popover(ctx, anchor);
            })
        };
        // First pass to lay out the popover and locate the "全部清除" button from the painted text.
        fn find_text(shape: &egui::epaint::Shape, needle: &str) -> Option<egui::Pos2> {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == needle => Some(t.pos + t.galley.size() * 0.5),
                egui::epaint::Shape::Vec(list) => list.iter().find_map(|s| find_text(s, needle)),
                _ => None,
            }
        }
        let _ = frame(&ctx, &mut app, Vec::new());
        let out = frame(&ctx, &mut app, Vec::new());
        for clipped in &out.shapes {
            if let Some(p) = find_text(&clipped.shape, t!("全部清除")) {
                clear_pos = Some(p);
            }
        }
        let pos = clear_pos.expect("全部清除 button should be rendered in filter popover");
        let press = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let release = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = frame(&ctx, &mut app, press);
        let _ = frame(&ctx, &mut app, release);
        assert!(app.tag_filter.is_empty(), "tag filter should be cleared");
        assert!(app.ext_filter.is_empty(), "ext filter should be cleared");
        assert_eq!(app.min_rating, 0, "rating filter should be cleared");
        assert!(app.color_filter.is_none(), "color filter should be cleared");
    }

    #[test]
    fn segmented_view_switcher_updates_view_mode() {
        let ctx = egui::Context::default();
        let mut app = crate::app::App::with_config(&ctx, crate::config::Config::default());
        assert_eq!(app.config.view_mode, ViewMode::Grid);

        fn find_text(shape: &egui::epaint::Shape, needle: &str) -> Option<egui::Pos2> {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == needle => Some(t.pos + t.galley.size() * 0.5),
                egui::epaint::Shape::Vec(list) => list.iter().find_map(|s| find_text(s, needle)),
                _ => None,
            }
        }
        let run = |app: &mut crate::app::App, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 600.0))),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| app.top_bar(ctx))
        };
        let _ = run(&mut app, Vec::new());
        let out = run(&mut app, Vec::new());
        let list_pos = out
            .shapes
            .iter()
            .find_map(|c| find_text(&c.shape, t!("清單")))
            .expect("List segment should be painted");
        let _ = run(
            &mut app,
            vec![
                egui::Event::PointerMoved(list_pos),
                egui::Event::PointerButton {
                    pos: list_pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let _ = run(
            &mut app,
            vec![
                egui::Event::PointerMoved(list_pos),
                egui::Event::PointerButton {
                    pos: list_pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert_eq!(app.config.view_mode, ViewMode::List);
    }
}
