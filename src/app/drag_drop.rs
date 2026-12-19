//! OS drag-and-drop handoff (dragging assets out of OrangeLink into NLEs or Explorer)
//! and Explorer file reveal helpers.

use super::*;

impl App {
    /// When thumbnails are dragged past the window edge, hand the files to the OS
    /// drag-and-drop so they can be dropped into Premiere, Explorer, etc.
    pub(super) fn maybe_drag_out(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if !self.config.drag_out {
            return;
        }
        let has_files = egui::DragAndDrop::payload::<DragFiles>(ctx).is_some();
        let has_ids = egui::DragAndDrop::payload::<DragIds>(ctx).is_some();
        if !has_files && !has_ids {
            return;
        }
        let screen = ctx.screen_rect().shrink(4.0);
        let pos = ctx.input(|i| i.pointer.latest_pos());
        if pos.is_some_and(|p| screen.contains(p)) || !left_button_down() {
            return;
        }
        let (paths, image, used_ids) = if let Some(files) = egui::DragAndDrop::payload::<DragFiles>(ctx) {
            let paths: Vec<PathBuf> = files.0.iter().filter(|p| p.is_file()).cloned().collect();
            (paths, drag::Image::Raw(fallback_drag_image()), Vec::new())
        } else {
            let Some(payload) = egui::DragAndDrop::payload::<DragIds>(ctx) else { return };
            let Some(lib) = &self.lib else { return };
            let items: Vec<&Item> = payload.0.iter().filter_map(|id| lib.items.get(id)).collect();
            let paths: Vec<PathBuf> = items.iter().map(|it| lib.file_path(it)).filter(|p| p.is_file()).collect();
            let thumb = items.first().map(|it| lib.thumb_path(&it.id)).filter(|p| p.is_file());
            let image = match thumb {
                Some(t) => drag::Image::File(t),
                None => drag::Image::Raw(fallback_drag_image()),
            };
            (paths, image, payload.0.clone())
        };
        if paths.is_empty() {
            return;
        }
        egui::DragAndDrop::clear_payload(ctx);
        self.dragged_out = paths.iter().cloned().collect();
        if !used_ids.is_empty() {
            self.mark_used(&used_ids);
        }
        self.drag_out_pos = pos.unwrap_or(screen.center());
        if let Err(e) = drag::start_drag(frame, drag::DragItem::Files(paths), image, |_, _| {}, drag::Options::default()) {
            self.toast(t!("無法拖曳到外部程式：{e}", e));
        }
        self.release_pointer = true;
        ctx.request_repaint();
    }
}

pub(super) fn show_in_explorer(path: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = crate::process::visible("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(dir) = path.parent() {
            let _ = open::that_detached(dir);
        }
    }
}

/// Physical key/button state, bypassing egui (which swallows some shortcuts).
#[cfg(windows)]
pub(super) fn key_down(vkey: i32) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    // SAFETY: takes an integer by value and returns one; no memory is shared.
    unsafe { GetAsyncKeyState(vkey) as u16 & 0x8000 != 0 }
}

#[cfg(not(windows))]
pub(super) fn key_down(_vkey: i32) -> bool {
    false
}

/// Whether the left mouse button is physically held. OLE drag-and-drop treats a
/// released button as "drop here", so never start one without it.
pub(super) fn left_button_down() -> bool {
    key_down(0x01)
}

/// Drag image for items without a thumbnail.
pub(super) fn fallback_drag_image() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(96, 96, image::Rgba([255, 140, 50, 200]));
    let mut out = std::io::Cursor::new(Vec::new());
    let _ = img.write_to(&mut out, image::ImageFormat::Png);
    out.into_inner()
}
