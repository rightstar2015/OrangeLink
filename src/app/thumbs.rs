//! Thumbnail texture lookup, loader queue polling, full-image requests, and LRU eviction.

use super::*;

impl App {
    /// Returns the thumbnail texture if loaded; otherwise queues it for loading.
    pub fn thumb_tex(&self, id: &str) -> Option<(egui::TextureId, egui::Vec2)> {
        match self.thumbs.tex.get(id) {
            Some(t) => {
                t.last_used.set(self.frame);
                Some((t.tex.id(), t.tex.size_vec2()))
            }
            None => {
                if !self.thumbs.failed.contains(id) {
                    self.thumbs.wants.borrow_mut().push(id.to_string());
                }
                None
            }
        }
    }

    pub(super) fn poll_loader(&mut self, ctx: &egui::Context) {
        while let Ok(loaded) = self.loader.rx.try_recv() {
            match loaded.kind {
                Kind::Thumb => {
                    self.thumbs.pending.remove(&loaded.id);
                    match loaded.image {
                        _ if loaded.skipped => {} // asked for again if it comes back on screen
                        Some(img) => {
                            let bytes = img.width() * img.height() * 4;
                            let tex = ctx.load_texture(format!("thumb-{}", loaded.id), img, egui::TextureOptions::LINEAR);
                            self.thumbs.tex.insert(loaded.id, Thumb { tex, bytes, last_used: Cell::new(self.frame) });
                        }
                        None => {
                            self.thumbs.failed.insert(loaded.id);
                        }
                    }
                }
                Kind::Compare => {
                    if let (Some(cmp), Some(img)) = (self.compare.as_mut().filter(|c| c.ids.contains(&loaded.id)), loaded.image) {
                        let tex = ctx.load_texture(format!("compare-{}", loaded.id), img, egui::TextureOptions::LINEAR);
                        cmp.tex.insert(loaded.id, tex);
                    }
                }
                Kind::Full => {
                    let shown = self.viewer.as_ref().is_some_and(|v| v.id == loaded.id);
                    // Textures only for the item still in the preview.
                    let animated = !loaded.frames.is_empty();
                    let frames = if !shown {
                        None
                    } else if animated {
                        Some(
                            loaded
                                .frames
                                .into_iter()
                                .enumerate()
                                .map(|(i, (img, delay))| {
                                    (ctx.load_texture(format!("anim-{}-{i}", loaded.id), img, egui::TextureOptions::LINEAR), delay)
                                })
                                .collect(),
                        )
                    } else {
                        loaded.image.map(|img| vec![(ctx.load_texture(format!("full-{}", loaded.id), img, egui::TextureOptions::LINEAR), 0.0)])
                    };
                    self.full.finish(loaded.id, shown, frames, animated, self.now);
                }
            }
        }
    }

    pub(super) fn request_full(&mut self, id: &str) {
        if !self.full.needs_request(id) {
            return;
        }
        let Some(lib) = &self.lib else { return };
        let Some(it) = lib.items.get(id) else { return };
        if !imaging::SUPPORTED_EXTS.contains(&it.ext.as_str())
            && !crate::font_sample::FONT_EXTS.contains(&it.ext.as_str())
            && it.ext != "cube"
        {
            // Not decodable here; the viewer shows the thumbnail or an icon.
            // The previous item's textures are not needed any more.
            self.full.close();
            return;
        }
        self.loader.request_full(id.to_string(), lib.file_path(it));
        self.full.start(id.to_string());
    }

    pub(super) fn evict_thumbs(&mut self) {
        let used = self.thumbs.tex.iter().map(|(id, t)| (id.clone(), t.last_used.get(), t.bytes)).collect();
        for id in lru_victims(used, self.frame, THUMB_BYTES) {
            self.thumbs.tex.remove(&id);
        }
    }
}
