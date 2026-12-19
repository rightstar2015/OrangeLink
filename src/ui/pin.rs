//! Always-on-top floating reference image viewports (`📌 釘選為置頂參考小窗`).

use super::*;
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver, TryRecvError},
};

/// Maximum number of simultaneous pinned reference windows.
pub const MAX_PINS: usize = 8;

/// One always-on-top floating reference image viewport.
pub struct PinnedImage {
    pub id: String,
    pub title: String,
    pub path: PathBuf,
    pub tex: Option<egui::TextureHandle>,
    rx: Option<Receiver<Option<egui::ColorImage>>>,
    failed: bool,
    pub zoom: f32,
    pub pan: egui::Vec2,
    pub opacity: f32,
}

impl PinnedImage {
    /// Starts decoding `path` on a background thread so the UI thread never blocks on disk I/O.
    pub fn new(id: String, title: String, path: PathBuf, ctx: &egui::Context) -> Self {
        let (tx, rx) = channel();
        let src = path.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let ext = crate::media::ext_of(&src);
            let decoded = if ext == "cube" {
                crate::imaging::render_cube_lut_specimen(&src, 1200, 750)
                    .map(|img| crate::imaging::to_color_image(&image::DynamicImage::ImageRgba8(img)))
            } else if crate::font_sample::is_font(&src) {
                std::fs::read(&src)
                    .ok()
                    .and_then(|b| crate::font_sample::specimen(&b, 1400))
                    .map(|img| crate::imaging::to_color_image(&image::DynamicImage::ImageRgba8(img)))
            } else {
                crate::imaging::decode_file(&src)
                    .ok()
                    .map(|img| crate::imaging::to_color_image(&crate::imaging::fit_for_view(img)))
            };
            let _ = tx.send(decoded);
            ctx2.request_repaint();
        });
        Self {
            id,
            title,
            path,
            tex: None,
            rx: Some(rx),
            failed: false,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            opacity: 1.0,
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok(Some(img)) => {
                self.tex = Some(ctx.load_texture(format!("pin-ref-{}", self.id), img, egui::TextureOptions::LINEAR));
                self.rx = None;
            }
            Ok(None) | Err(TryRecvError::Disconnected) => {
                self.failed = true;
                self.rx = None;
            }
            Err(TryRecvError::Empty) => {}
        }
    }
}

impl App {
    /// Pins `id` into an always-on-top floating reference viewport (deduplicated, capped at `MAX_PINS`).
    pub fn pin_reference(&mut self, id: &str, ctx: &egui::Context) {
        if self.pins.iter().any(|p| p.id == id) {
            self.toast(t!("這張圖片已經釘選在置頂小窗了"));
            return;
        }
        if self.pins.len() >= MAX_PINS {
            self.toast(t!("最多同時釘選 {max} 張參考小窗", max = MAX_PINS));
            return;
        }
        let Some(lib) = &self.lib else { return };
        let Some(it) = lib.items.get(id) else { return };
        let path = lib.file_path(it);
        self.pins.push(PinnedImage::new(id.to_string(), it.name.clone(), path, ctx));
    }

    /// Closes and removes a pinned reference viewport by item ID.
    pub fn unpin_reference(&mut self, id: &str) {
        self.pins.retain(|p| p.id != id);
    }

    /// Renders every active always-on-top pinned reference viewport.
    pub fn show_pins(&mut self, ctx: &egui::Context) {
        if self.pins.is_empty() {
            return;
        }
        let mut to_close: Vec<String> = Vec::new();
        for pin in &mut self.pins {
            pin.poll(ctx);
            let viewport_id = egui::ViewportId::from_hash_of(("pin-ref", &pin.id));
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("📌 {}", pin.title))
                .with_always_on_top()
                .with_inner_size([420.0, 420.0]);
            let mut close = false;
            ctx.show_viewport_immediate(viewport_id, builder, |vctx, _class| {
                if vctx.input(|i| i.viewport().close_requested()) {
                    close = true;
                    return;
                }
                egui::TopBottomPanel::top(egui::Id::new(("pin-bar", &pin.id)))
                    .frame(egui::Frame::none().fill(tokens().bg_panel).inner_margin(egui::Margin::symmetric(8.0, 4.0)))
                    .show(vctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t!("亮度")).small().color(tokens().text_muted));
                            ui.spacing_mut().slider_width = 80.0;
                            ui.add(egui::Slider::new(&mut pin.opacity, 0.2..=1.0).show_value(false));
                            if ui.small_button(t!("重設")).on_hover_text(t!("恢復原始縮放與位置")).clicked() {
                                pin.zoom = 1.0;
                                pin.pan = egui::Vec2::ZERO;
                            }
                            ui.label(RichText::new(format!("{:.0}%", pin.zoom * 100.0)).small().monospace().weak())
                                .on_hover_text(pin.path.display().to_string());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("✖").on_hover_text(t!("關閉參考小窗")).clicked() {
                                    close = true;
                                }
                            });
                        });
                    });
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(Color32::from_rgb(18, 18, 22)))
                    .show(vctx, |ui| {
                        let rect = ui.available_rect_before_wrap();
                        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
                        if resp.hovered() {
                            let scroll = vctx.input(|i| i.raw_scroll_delta.y);
                            if scroll != 0.0 {
                                let factor = if scroll > 0.0 { 1.12 } else { 1.0 / 1.12 };
                                pin.zoom = (pin.zoom * factor).clamp(0.1, 16.0);
                            }
                        }
                        if resp.dragged() {
                            pin.pan += resp.drag_delta();
                        }
                        if resp.double_clicked() {
                            pin.zoom = 1.0;
                            pin.pan = egui::Vec2::ZERO;
                        }
                        let painter = ui.painter_at(rect);
                        if let Some(tex) = &pin.tex {
                            let size = tex.size_vec2();
                            let fit = (rect.width() / size.x.max(1.0)).min(rect.height() / size.y.max(1.0));
                            let draw_size = size * fit * pin.zoom;
                            let draw_rect = Rect::from_center_size(rect.center() + pin.pan, draw_size);
                            let tint = Color32::WHITE.gamma_multiply(pin.opacity);
                            painter.image(tex.id(), draw_rect, UV, tint);
                        } else if pin.failed {
                            painter.text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                t!("無法載入參考圖片"),
                                FontId::proportional(14.0),
                                tokens().text_muted,
                            );
                        } else {
                            painter.text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                t!("載入中…"),
                                FontId::proportional(14.0),
                                tokens().text_muted,
                            );
                        }
                    });
            });
            if close {
                to_close.push(pin.id.clone());
            }
        }
        for id in to_close {
            self.unpin_reference(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_reference_adds_deduplicates_caps_and_unpins() {
        let dir = std::env::temp_dir().join(format!("orangelink-pins-{}", crate::model::new_id()));
        let mut lib = Library::create(&dir).unwrap();
        for i in 0..=MAX_PINS {
            let id = format!("img-{i}");
            let it: crate::model::Item = serde_json::from_value(serde_json::json!({
                "id": id,
                "name": format!("Ref {i}"),
                "ext": "png",
                "kind": "image",
                "file_name": format!("ref_{i}.png"),
                "size": 100,
                "width": 64,
                "height": 64,
                "added_at": 1,
                "modified_at": 1
            }))
            .unwrap();
            lib.items.insert(id, it);
        }
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, crate::config::Config::default());
        app.lib = Some(lib);

        // Pin via Action::PinReference
        app.act(Action::PinReference("img-0".into()));
        app.process_actions(&ctx);
        assert_eq!(app.pins.len(), 1);
        assert_eq!(app.pins[0].id, "img-0");

        // Pinning the same ID again does not duplicate
        app.act(Action::PinReference("img-0".into()));
        app.process_actions(&ctx);
        assert_eq!(app.pins.len(), 1);

        // Fill up to MAX_PINS; an extra pin is rejected
        for i in 1..=MAX_PINS {
            app.act(Action::PinReference(format!("img-{i}")));
        }
        app.process_actions(&ctx);
        assert_eq!(app.pins.len(), MAX_PINS);

        // Unpinning removes only the specified ID
        app.unpin_reference("img-0");
        assert_eq!(app.pins.len(), MAX_PINS - 1);
        assert!(!app.pins.iter().any(|p| p.id == "img-0"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
