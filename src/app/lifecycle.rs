//! Window lifecycle helpers: save-on-close guard and geometry tracking.

use super::*;

impl App {
    /// Saves before the window closes. If saving fails the close is cancelled
    /// and the user picks between staying (to fix it and retry) and closing anyway.
    pub(super) fn guard_close(&mut self, ctx: &egui::Context) {
        if self.force_close || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        let Some(lib) = &mut self.lib else { return };
        if let Err(e) = lib.flush() {
            crate::log::error("save", format!("關閉前儲存失敗：{e:#}"));
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::Confirm {
                message: t!("有修改沒能儲存：\n{e}\n\n按「確定」仍要關閉，沒存到的修改會遺失。\n按「取消」留在程式中，處理好問題（例如關掉鎖住檔案的程式、清出磁碟空間）後再關閉一次即可重試。", e = format!("{:#}", e)),
                on_yes: Confirmed::CloseUnsaved,
            });
        }
    }

    /// Keeps `config.window` up to date (saved on exit). While maximized or
    /// minimized only the flag changes, so the normal size is kept for restoring.
    pub(super) fn track_window(&mut self, ctx: &egui::Context) {
        let (outer, inner, maximized, minimized, ppp) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.maximized, v.minimized, v.native_pixels_per_point)
        });
        if minimized == Some(true) {
            return;
        }
        let maximized = maximized.unwrap_or(false);
        let mut geom = self.config.window;
        match (geom.as_mut(), outer, inner) {
            (Some(g), _, _) if maximized => g.maximized = true,
            (_, Some(o), Some(r)) if !maximized => {
                geom = Some(crate::config::WindowGeom {
                    x: o.min.x,
                    y: o.min.y,
                    w: r.width(),
                    h: r.height(),
                    maximized: false,
                    ppp: ppp.unwrap_or(1.0),
                });
            }
            _ => {}
        }
        self.config.window = geom;
    }
}
