//! System Installed Fonts browser ("已安裝字體" view).
//!
//! Scans Windows system & user font directories on a background thread, renders
//! live specimen previews asynchronously off the UI thread with LRU texture
//! eviction and 1:1 pixel aspect ratio, and supports starring favorite fonts,
//! side-by-side multi-font comparison, copying Family / PostScript names,
//! revealing font files, or link-importing them into OrangeLink.

use super::*;
use crate::font_sample::{self, SystemFontInfo};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        mpsc::{channel, Receiver},
        Arc, Condvar, Mutex,
    },
};

const PREVIEW_CACHE_MAX: usize = 240;
const PREVIEW_CACHE_KEEP: usize = 180;
const PREVIEW_RENDER_W: u32 = 720;
const DEBOUNCE_SECS: f64 = 0.14;
const MAX_COMPARE_FONTS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PreviewKey {
    path: PathBuf,
    face_index: u32,
    text: String,
    px: u32,
    dark: bool,
}

enum PreviewSlot {
    Pending,
    Ready(Option<egui::TextureHandle>),
}

#[derive(Default)]
struct WorkerQueue {
    /// LIFO stack of visible preview keys waiting to be rendered (capped to 40).
    jobs: Vec<PreviewKey>,
    closed: bool,
}

struct FontWorker {
    shared: Arc<(Mutex<WorkerQueue>, Condvar)>,
    rx: Receiver<(PreviewKey, Option<egui::ColorImage>)>,
}

impl FontWorker {
    fn start(ctx: egui::Context) -> Self {
        let shared = Arc::new((Mutex::new(WorkerQueue::default()), Condvar::new()));
        let (tx, rx) = channel();
        let shared2 = shared.clone();
        std::thread::spawn(move || {
            // Keep a few recently read font files in worker memory so `.ttc` sub-faces
            // and live text edits don't re-read 25 MB CJK font files from disk.
            let mut byte_cache: Vec<(PathBuf, Arc<Vec<u8>>)> = Vec::with_capacity(8);
            loop {
                let job = {
                    let (lock, cvar) = &*shared2;
                    let mut q = crate::lock(lock);
                    while q.jobs.is_empty() && !q.closed {
                        q = cvar.wait(q).unwrap_or_else(|e| e.into_inner());
                    }
                    if q.closed {
                        return;
                    }
                    q.jobs.pop()
                };
                let Some(key) = job else { continue };
                let img = if font_sample::is_font(&key.path) {
                    let bytes = if let Some(pos) = byte_cache.iter().position(|(p, _)| *p == key.path) {
                        let entry = byte_cache.remove(pos);
                        let b = entry.1.clone();
                        byte_cache.push(entry);
                        Some(b)
                    } else {
                        std::fs::read(&key.path).ok().map(|v| {
                            let arc = Arc::new(v);
                            if byte_cache.len() >= 8 {
                                byte_cache.remove(0);
                            }
                            byte_cache.push((key.path.clone(), arc.clone()));
                            arc
                        })
                    };
                    bytes
                        .and_then(|b| font_sample::render_preview_line_face(&b, key.face_index, &key.text, key.px as f32, PREVIEW_RENDER_W, key.dark))
                        .map(|rgba| egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba.into_raw()))
                } else {
                    None
                };
                if tx.send((key, img)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self { shared, rx }
    }

    fn request(&self, key: PreviewKey) {
        let (lock, cvar) = &*self.shared;
        let mut q = crate::lock(lock);
        q.jobs.retain(|k| k != &key);
        if q.jobs.len() >= 40 {
            q.jobs.remove(0);
        }
        q.jobs.push(key);
        cvar.notify_one();
    }
}

impl Drop for FontWorker {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shared;
        crate::lock(lock).closed = true;
        cvar.notify_all();
    }
}

/// State for the system installed fonts browser.
pub struct InstalledFontsState {
    pub fonts: Vec<SystemFontInfo>,
    pub loaded: bool,
    pub scanning: Option<Receiver<Vec<SystemFontInfo>>>,
    pub search: String,
    pub sample_text: String,
    pub sample_size: f32,
    /// Debounced text & size actually used for background specimen rendering.
    active_text: String,
    active_size: u32,
    debounce_until: Option<f64>,
    pub favorites_only: bool,
    /// Font IDs (`SystemFontInfo::id_key()`) pinned to the side-by-side comparison strip.
    pub compare_ids: Vec<String>,
    previews: HashMap<PreviewKey, (PreviewSlot, u64)>,
    worker: Option<FontWorker>,
}

impl Default for InstalledFontsState {
    fn default() -> Self {
        let default_text = "永東國 The quick brown fox 12345".to_string();
        Self {
            fonts: Vec::new(),
            loaded: false,
            scanning: None,
            search: String::new(),
            sample_text: default_text.clone(),
            sample_size: 32.0,
            active_text: default_text,
            active_size: 32,
            debounce_until: None,
            favorites_only: false,
            compare_ids: Vec::new(),
            previews: HashMap::new(),
            worker: None,
        }
    }
}

/// Pure LRU helper: picks keys to evict when cache exceeds `max_entries`,
/// keeping every entry touched in `current_frame` untouched.
fn evict_font_lru<K: Clone + Eq + std::hash::Hash>(
    entries: &mut HashMap<K, (PreviewSlot, u64)>,
    current_frame: u64,
    max_entries: usize,
    keep_entries: usize,
) {
    if entries.len() <= max_entries {
        return;
    }
    let mut off_screen: Vec<(K, u64)> = entries
        .iter()
        .filter(|(_, (_, last))| *last < current_frame)
        .map(|(k, (_, last))| (k.clone(), *last))
        .collect();
    off_screen.sort_by_key(|(_, last)| *last);
    let need_drop = entries.len().saturating_sub(keep_entries);
    for (k, _) in off_screen.into_iter().take(need_drop) {
        entries.remove(&k);
    }
}

impl InstalledFontsState {
    pub fn start_scan(&mut self, ctx: &egui::Context) {
        if self.scanning.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let list = font_sample::scan_installed_fonts();
            let _ = tx.send(list);
            ctx2.request_repaint();
        });
        self.scanning = Some(rx);
    }

    pub fn poll(&mut self, ctx: &egui::Context, now: f64, frame: u64) {
        if let Some(rx) = &self.scanning {
            if let Ok(list) = rx.try_recv() {
                self.fonts = list;
                self.loaded = true;
                self.scanning = None;
                self.previews.clear();
            }
        }

        let want_px = self.sample_size.round() as u32;
        if self.sample_text != self.active_text || want_px != self.active_size {
            match self.debounce_until {
                None => {
                    self.debounce_until = Some(now + DEBOUNCE_SECS);
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(DEBOUNCE_SECS));
                }
                Some(due) if now >= due => {
                    self.active_text = self.sample_text.clone();
                    self.active_size = want_px;
                    self.debounce_until = None;
                }
                Some(due) => {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64((due - now).max(0.01)));
                }
            }
        } else {
            self.debounce_until = None;
        }

        if let Some(worker) = &self.worker {
            while let Ok((key, img)) = worker.rx.try_recv() {
                let tex = img.map(|ci| {
                    ctx.load_texture(
                        format!("sysfont-{}#{}", key.path.display(), key.face_index),
                        ci,
                        egui::TextureOptions::LINEAR,
                    )
                });
                let last = self.previews.get(&key).map_or(frame, |(_, f)| *f);
                self.previews.insert(key, (PreviewSlot::Ready(tex), last));
            }
        }
        evict_font_lru(&mut self.previews, frame, PREVIEW_CACHE_MAX, PREVIEW_CACHE_KEEP);
    }

    /// Requests an asynchronous preview for `font` without doing any UI-thread I/O.
    /// Returns `Some(Some((id, size)))` when ready, `Some(None)` when unsupported, or `None` while rendering.
    fn preview_for(&mut self, ctx: &egui::Context, font: &SystemFontInfo, dark: bool, frame: u64) -> Option<Option<(egui::TextureId, egui::Vec2)>> {
        if !font_sample::is_font(&font.path) {
            return Some(None);
        }
        if self.worker.is_none() {
            self.worker = Some(FontWorker::start(ctx.clone()));
        }
        let key = PreviewKey {
            path: font.path.clone(),
            face_index: font.face_index,
            text: self.active_text.clone(),
            px: self.active_size,
            dark,
        };
        if let Some((slot, last)) = self.previews.get_mut(&key) {
            *last = frame;
            return match slot {
                PreviewSlot::Pending => None,
                PreviewSlot::Ready(Some(tex)) => Some(Some((tex.id(), tex.size_vec2()))),
                PreviewSlot::Ready(None) => Some(None),
            };
        }
        if let Some(w) = &self.worker {
            w.request(key.clone());
        }
        self.previews.insert(key, (PreviewSlot::Pending, frame));
        None
    }
}

/// Draws a font specimen texture at true 1:1 pixel aspect ratio, cropping cleanly on the right
/// instead of squashing glyphs when the card is narrower than `PREVIEW_RENDER_W`.
fn draw_specimen_1to1(ui: &mut Ui, tex_id: egui::TextureId, tex_size: egui::Vec2) {
    let avail_w = ui.available_width().max(80.0);
    let draw_w = tex_size.x.min(avail_w);
    let draw_h = tex_size.y;
    let u_max = (draw_w / tex_size.x.max(1.0)).clamp(0.01, 1.0);
    let img = egui::Image::new(egui::load::SizedTexture::new(tex_id, vec2(draw_w, draw_h)))
        .uv(Rect::from_min_max(pos2(0.0, 0.0), pos2(u_max, 1.0)));
    ui.add(img);
}

impl App {
    pub fn installed_fonts_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let frame_no = self.frame;
        self.installed_fonts.poll(&ctx, self.now, frame_no);
        if !self.installed_fonts.loaded && self.installed_fonts.scanning.is_none() {
            self.installed_fonts.start_scan(&ctx);
        }

        let t = tokens();
        let dark = ui.visuals().dark_mode;
        let fav_count = self.config.favorite_fonts.len();
        let cmp_count = self.installed_fonts.compare_ids.len();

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
                            .hint_text(t!("🔍 搜尋中英字體名、PostScript…"))
                            .desired_width(190.0),
                    );
                    if ui
                        .selectable_label(self.installed_fonts.favorites_only, t!("★ 收藏 ({fav_count})", fav_count))
                        .on_hover_text(t!("只顯示標記星號收藏的常用字體"))
                        .clicked()
                    {
                        self.installed_fonts.favorites_only = !self.installed_fonts.favorites_only;
                    }
                    ui.label(RichText::new(t!("預覽文字")).small().weak());
                    ui.add(
                        TextEdit::singleline(&mut self.installed_fonts.sample_text)
                            .hint_text(t!("輸入自訂預覽文字…"))
                            .desired_width(220.0),
                    );
                    ui.label(RichText::new(t!("大小")).small().weak());
                    ui.spacing_mut().slider_width = 76.0;
                    if ui.add(egui::Slider::new(&mut self.installed_fonts.sample_size, 20.0..=56.0).show_value(false)).changed() {
                        // Debounce is handled in `InstalledFontsState::poll`.
                    }
                    ui.label(RichText::new(format!("{} px", self.installed_fonts.sample_size.round() as u32)).small().monospace().weak());
                    if cmp_count > 0 && ui.button(t!("清除並排 ({cmp_count})", cmp_count)).clicked() {
                        self.installed_fonts.compare_ids.clear();
                    }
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

        let mut copy_text: Option<(String, String)> = None;
        let mut reveal_path: Option<PathBuf> = None;
        let mut import_path: Option<PathBuf> = None;
        let mut toggle_fav: Option<String> = None;
        let mut toggle_cmp: Option<String> = None;

        // Side-by-side comparison tray when fonts are pinned.
        if !self.installed_fonts.compare_ids.is_empty() {
            let pinned: Vec<SystemFontInfo> = self
                .installed_fonts
                .compare_ids
                .iter()
                .filter_map(|id| self.installed_fonts.fonts.iter().find(|f| f.id_key() == *id).cloned())
                .collect();
            if !pinned.is_empty() {
                egui::Frame::none()
                    .fill(t.bg_faint)
                    .stroke(Stroke::new(1.0_f32, accent().gamma_multiply(0.55)))
                    .rounding(rounding())
                    .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t!("⚖ 並排試字對照（{n} / {max}）", n = pinned.len(), max = MAX_COMPARE_FONTS)).strong().color(accent()));
                            ui.label(RichText::new(t!("同步套用上方預覽文字與字級，方便挑選標題／字幕字型")).small().weak());
                        });
                        ui.add_space(4.0);
                        let cols = if ui.available_width() >= 760.0 && pinned.len() >= 2 { 2 } else { 1 };
                        for pair in pinned.chunks(cols) {
                            ui.columns(cols, |uis| {
                                for (col_idx, font) in pair.iter().enumerate() {
                                    let ui = &mut uis[col_idx];
                                    egui::Frame::none()
                                        .fill(t.bg_elevated)
                                        .stroke(Stroke::new(1.0_f32, t.separator))
                                        .rounding(rounding())
                                        .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(&font.name).strong());
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if ui.small_button("✖").on_hover_text(t!("移出並排試字")).clicked() {
                                                        toggle_cmp = Some(font.id_key());
                                                    }
                                                    if ui.small_button("PS").on_hover_text(t!("複製 PostScript 名稱：{ps}", ps = font.postscript)).clicked() {
                                                        copy_text = Some((font.postscript.clone(), font.postscript.clone()));
                                                    }
                                                    if ui.small_button(t!("複製")).on_hover_text(t!("複製字體家族名稱")).clicked() {
                                                        copy_text = Some((font.family.clone(), font.family.clone()));
                                                    }
                                                });
                                            });
                                            match self.installed_fonts.preview_for(&ctx, font, dark, frame_no) {
                                                Some(Some((tex_id, tex_size))) => draw_specimen_1to1(ui, tex_id, tex_size),
                                                Some(None) => {
                                                    ui.label(RichText::new(t!("（此字體格式不支援即時預覽）")).small().weak());
                                                }
                                                None => {
                                                    ui.horizontal(|ui| {
                                                        ui.spinner();
                                                        ui.label(RichText::new(t!("產生預覽中…")).small().weak());
                                                    });
                                                }
                                            }
                                        });
                                }
                            });
                            ui.add_space(4.0);
                        }
                    });
                ui.add_space(6.0);
            }
        }

        let terms: Vec<String> = self
            .installed_fonts
            .search
            .split_whitespace()
            .map(|s| s.to_lowercase())
            .collect();
        let fav_only = self.installed_fonts.favorites_only;
        let fav_set: std::collections::HashSet<&str> = self.config.favorite_fonts.iter().map(String::as_str).collect();
        let filtered: Vec<SystemFontInfo> = self
            .installed_fonts
            .fonts
            .iter()
            .filter(|f| (!fav_only || fav_set.contains(f.id_key().as_str())) && terms.iter().all(|q| f.search_key.contains(q)))
            .cloned()
            .collect();

        ui.label(
            RichText::new(t!(
                "共顯示 {shown} / {total} 套已安裝字體",
                shown = filtered.len(),
                total = self.installed_fonts.fonts.len()
            ))
            .small()
            .weak(),
        );
        ui.add_space(4.0);

        if filtered.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new(t!("找不到符合條件的已安裝字體")).weak());
            });
        } else {
            let est_h = (self.installed_fonts.active_size as f32 + 58.0).clamp(86.0, 152.0);
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for font in &filtered {
                    let (card_rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(260.0), est_h), Sense::hover());
                    if !ui.is_rect_visible(card_rect) {
                        ui.add_space(6.0);
                        continue;
                    }
                    let id_key = font.id_key();
                    let is_fav = self.config.favorite_fonts.contains(&id_key);
                    let in_cmp = self.installed_fonts.compare_ids.contains(&id_key);

                    ui.painter().rect_filled(card_rect, rounding(), t.bg_elevated);
                    let border = if in_cmp {
                        Stroke::new(1.2_f32, accent().gamma_multiply(0.8))
                    } else {
                        Stroke::new(1.0_f32, t.separator)
                    };
                    ui.painter().rect_stroke(card_rect, rounding(), border);

                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card_rect.shrink2(vec2(10.0, 7.0))), |ui| {
                        ui.horizontal(|ui| {
                            let star_lbl = if is_fav {
                                RichText::new("★").color(star())
                            } else {
                                RichText::new("☆").weak()
                            };
                            if ui
                                .add(egui::Button::new(star_lbl).frame(false))
                                .on_hover_text(if is_fav { t!("取消收藏字體") } else { t!("加入常用字體收藏") })
                                .clicked()
                            {
                                toggle_fav = Some(id_key.clone());
                            }
                            ui.label(RichText::new(&font.name).strong());
                            let badge = if font.ext == "ttc" {
                                format!("TTC #{}", font.face_index + 1)
                            } else {
                                font.ext.to_uppercase()
                            };
                            ui.label(RichText::new(badge).small().monospace().color(accent()));
                            if !font.postscript.eq_ignore_ascii_case(&font.family) {
                                ui.label(RichText::new(&font.postscript).small().monospace().weak());
                            }
                            ui.label(RichText::new(human_size(font.size)).small().weak());

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .small_button(t!("＋ 匯入"))
                                    .on_hover_text(t!("以連結方式匯入此字體到 OrangeLink 資源庫"))
                                    .clicked()
                                {
                                    import_path = Some(font.path.clone());
                                }
                                if ui.small_button(t!("📂 開啟位置")).clicked() {
                                    reveal_path = Some(font.path.clone());
                                }
                                if ui
                                    .small_button("PS")
                                    .on_hover_text(t!("複製 PostScript 名稱：{ps}", ps = font.postscript))
                                    .clicked()
                                {
                                    copy_text = Some((font.postscript.clone(), font.postscript.clone()));
                                }
                                if ui
                                    .small_button(t!("📋 複製名稱"))
                                    .on_hover_text(t!("複製字體家族名稱：{name}", name = font.family))
                                    .clicked()
                                {
                                    copy_text = Some((font.family.clone(), font.family.clone()));
                                }
                                if ui
                                    .selectable_label(in_cmp, t!("⚖ 試字"))
                                    .on_hover_text(t!("釘選到上方並排試字對照區（最多 {max} 款）", max = MAX_COMPARE_FONTS))
                                    .clicked()
                                {
                                    toggle_cmp = Some(id_key);
                                }
                            });
                        });
                        ui.add_space(4.0);
                        match self.installed_fonts.preview_for(&ctx, font, dark, frame_no) {
                            Some(Some((tex_id, tex_size))) => draw_specimen_1to1(ui, tex_id, tex_size),
                            Some(None) => {
                                ui.label(RichText::new(t!("（此字體格式不支援即時預覽）")).small().weak());
                            }
                            None => {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(RichText::new(t!("產生預覽中…")).small().weak());
                                });
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
            });
        }

        if let Some(id_key) = toggle_fav {
            if let Some(pos) = self.config.favorite_fonts.iter().position(|x| *x == id_key) {
                self.config.favorite_fonts.remove(pos);
            } else {
                self.config.favorite_fonts.push(id_key);
            }
            self.config.save();
        }
        if let Some(id_key) = toggle_cmp {
            if let Some(pos) = self.installed_fonts.compare_ids.iter().position(|x| *x == id_key) {
                self.installed_fonts.compare_ids.remove(pos);
            } else if self.installed_fonts.compare_ids.len() < MAX_COMPARE_FONTS {
                self.installed_fonts.compare_ids.push(id_key);
            } else {
                self.toast(t!("並排試字最多同時釘選 {max} 套字體", max = MAX_COMPARE_FONTS));
            }
        }
        if let Some((text, shown)) = copy_text {
            ctx.copy_text(text);
            self.toast(t!("已複製字體名稱：{name}", name = shown));
        }
        if let Some(path) = reveal_path {
            self.act(Action::RevealPath(path));
        }
        if let Some(path) = import_path {
            self.act(Action::StartImport { paths: vec![path], link: true });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_lru_evicts_oldest_offscreen_entries_without_dropping_current_frame() {
        let mut cache: HashMap<u32, (PreviewSlot, u64)> = HashMap::new();
        // 3 old off-screen entries (frames 1, 2, 3) and 2 visible on current frame (10).
        for (k, f) in [(1, 1), (2, 2), (3, 3), (4, 10), (5, 10)] {
            cache.insert(k, (PreviewSlot::Pending, f));
        }
        evict_font_lru(&mut cache, 10, 4, 3);
        assert_eq!(cache.len(), 3);
        assert!(!cache.contains_key(&1) && !cache.contains_key(&2), "oldest off-screen entries evicted first");
        assert!(cache.contains_key(&3) && cache.contains_key(&4) && cache.contains_key(&5));
    }

    #[test]
    fn preview_requests_run_asynchronously_off_the_ui_thread() {
        let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let candidate = PathBuf::from(format!(r"{windir}\Fonts\arial.ttf"));
        if !candidate.is_file() {
            return;
        }
        let ctx = egui::Context::default();
        let mut state = InstalledFontsState::default();
        let font = SystemFontInfo {
            name: "Arial".into(),
            family: "Arial".into(),
            postscript: "ArialMT".into(),
            search_key: "arial arialmt ttf".into(),
            path: candidate,
            face_index: 0,
            ext: "ttf".into(),
            size: 100,
        };
        // First call returns None immediately (queued on worker, zero synchronous I/O).
        assert!(state.preview_for(&ctx, &font, true, 1).is_none());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut ready = false;
        while std::time::Instant::now() < deadline {
            state.poll(&ctx, 1.0, 2);
            if let Some(Some((_, sz))) = state.preview_for(&ctx, &font, true, 2) {
                assert_eq!(sz.x as u32, PREVIEW_RENDER_W);
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert!(ready, "background font worker should deliver rendered texture");
    }
}
