//! System Installed Fonts browser ("已安裝字體" view).
//!
//! Scans Windows system & user font directories on first visit, renders live
//! specimen previews on demand with custom preview text & font size, and lets
//! users copy font names, reveal font files, or link-import them into OrangeLink.

use super::*;
use crate::font_sample::{self, SystemFontInfo};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::mpsc::Receiver,
};

/// State for the system installed fonts browser.
pub struct InstalledFontsState {
    pub fonts: Vec<SystemFontInfo>,
    pub loaded: bool,
    pub scanning: Option<Receiver<Vec<SystemFontInfo>>>,
    pub search: String,
    pub sample_text: String,
    pub sample_size: f32,
    /// Cached preview textures keyed by `(path, sample_text, rounded_px, dark)`.
    previews: HashMap<(PathBuf, String, u32, bool), Option<egui::TextureHandle>>,
}

impl Default for InstalledFontsState {
    fn default() -> Self {
        Self {
            fonts: Vec::new(),
            loaded: false,
            scanning: None,
            search: String::new(),
            sample_text: "永東國 The quick brown fox 12345".into(),
            sample_size: 32.0,
            previews: HashMap::new(),
        }
    }
}

impl InstalledFontsState {
    pub fn start_scan(&mut self, ctx: &egui::Context) {
        if self.scanning.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let list = font_sample::scan_installed_fonts();
            let _ = tx.send(list);
            ctx2.request_repaint();
        });
        self.scanning = Some(rx);
    }

    pub fn poll(&mut self) {
        if let Some(rx) = &self.scanning {
            if let Ok(list) = rx.try_recv() {
                self.fonts = list;
                self.loaded = true;
                self.scanning = None;
                self.previews.clear();
            }
        }
    }

    fn preview_for(&mut self, ctx: &egui::Context, font: &SystemFontInfo, dark: bool) -> Option<egui::TextureId> {
        let px = self.sample_size.round() as u32;
        let key = (font.path.clone(), self.sample_text.clone(), px, dark);
        if self.previews.len() > 240 {
            self.previews.clear();
        }
        let entry = self.previews.entry(key).or_insert_with(|| {
            if !font_sample::is_font(&font.path) {
                return None;
            }
            let bytes = std::fs::read(&font.path).ok()?;
            let img = font_sample::render_preview_line(&bytes, &self.sample_text, px as f32, 680, dark)?;
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img.into_raw());
            Some(ctx.load_texture(format!("sysfont-{}", font.name), ci, egui::TextureOptions::LINEAR))
        });
        entry.as_ref().map(|t| t.id())
    }
}

impl App {
    pub fn installed_fonts_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.installed_fonts.poll();
        if !self.installed_fonts.loaded && self.installed_fonts.scanning.is_none() {
            self.installed_fonts.start_scan(&ctx);
        }

        let t = tokens();
        let dark = ui.visuals().dark_mode;

        egui::Frame::none()
            .fill(t.bg_panel)
            .stroke(Stroke::new(1.0_f32, t.separator))
            .rounding(rounding())
            .inner_margin(egui::Margin::symmetric(10.0, 8.0))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t!("💻 已安裝字體")).strong().color(accent()));
                    ui.separator();
                    ui.add(
                        TextEdit::singleline(&mut self.installed_fonts.search)
                            .hint_text(t!("🔍 搜尋字體名稱…"))
                            .desired_width(180.0),
                    );
                    ui.label(RichText::new(t!("預覽文字")).small().weak());
                    ui.add(
                        TextEdit::singleline(&mut self.installed_fonts.sample_text)
                            .hint_text(t!("輸入自訂預覽文字…"))
                            .desired_width(240.0),
                    );
                    ui.label(RichText::new(t!("大小")).small().weak());
                    ui.spacing_mut().slider_width = 80.0;
                    ui.add(egui::Slider::new(&mut self.installed_fonts.sample_size, 20.0..=56.0).show_value(false));
                    ui.label(RichText::new(format!("{} px", self.installed_fonts.sample_size.round() as u32)).small().monospace().weak());
                    if ui.button(t!("🔄 重新掃描")).clicked() {
                        self.installed_fonts.start_scan(&ctx);
                    }
                });
            });

        ui.add_space(6.0);

        if self.installed_fonts.scanning.is_some() && !self.installed_fonts.loaded {
            ui.centered_and_justified(|ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(t!("正在掃描系統已安裝字體…"));
                });
            });
            return;
        }

        let q = self.installed_fonts.search.trim().to_lowercase();
        let filtered: Vec<SystemFontInfo> = self
            .installed_fonts
            .fonts
            .iter()
            .filter(|f| q.is_empty() || f.name.to_lowercase().contains(&q) || f.ext.contains(&q))
            .cloned()
            .collect();

        ui.label(RichText::new(t!("共顯示 {shown} / {total} 套已安裝字體", shown = filtered.len(), total = self.installed_fonts.fonts.len())).small().weak());
        ui.add_space(4.0);

        if filtered.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new(t!("找不到符合條件的已安裝字體")).weak());
            });
            return;
        }

        let mut copy_name: Option<String> = None;
        let mut reveal_path: Option<PathBuf> = None;
        let mut import_path: Option<PathBuf> = None;

        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for font in &filtered {
                let est_h = (self.installed_fonts.sample_size + 58.0).clamp(84.0, 150.0);
                let (card_rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(260.0), est_h), Sense::hover());
                if !ui.is_rect_visible(card_rect) {
                    ui.add_space(6.0);
                    continue;
                }
                ui.painter().rect_filled(card_rect, rounding(), t.bg_elevated);
                ui.painter().rect_stroke(card_rect, rounding(), Stroke::new(1.0_f32, t.separator));

                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card_rect.shrink2(vec2(10.0, 8.0))), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&font.name).strong());
                        ui.label(RichText::new(font.ext.to_uppercase()).small().monospace().color(accent()));
                        ui.label(RichText::new(human_size(font.size)).small().weak());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button(t!("＋ 匯入")).on_hover_text(t!("以連結方式匯入此字體到 OrangeLink 資源庫")).clicked() {
                                import_path = Some(font.path.clone());
                            }
                            if ui.small_button(t!("📂 開啟位置")).clicked() {
                                reveal_path = Some(font.path.clone());
                            }
                            if ui.small_button(t!("📋 複製名稱")).clicked() {
                                copy_name = Some(font.name.clone());
                            }
                        });
                    });
                    ui.add_space(4.0);
                    if let Some(tex) = self.installed_fonts.preview_for(&ctx, font, dark) {
                        let avail = ui.available_size();
                        let h = (avail.y).clamp(28.0, 90.0);
                        let w = avail.x.clamp(120.0, 680.0);
                        ui.image(egui::load::SizedTexture::new(tex, vec2(w, h)));
                    } else {
                        ui.label(RichText::new(t!("（此字體格式不支援即時預覽）")).small().weak());
                    }
                });
                ui.add_space(6.0);
            }
        });

        if let Some(name) = copy_name {
            ctx.copy_text(name.clone());
            self.toast(t!("已複製字體名稱：{name}", name));
        }
        if let Some(path) = reveal_path {
            self.act(Action::RevealPath(path));
        }
        if let Some(path) = import_path {
            self.act(Action::StartImport { paths: vec![path], link: true });
        }
    }
}
