//! Keyboard shortcuts for the grid, image/PDF preview, and video/audio studio.

use super::*;

impl App {
    pub(super) fn handle_keys(&mut self, ctx: &egui::Context) {
        // The side-by-side view takes only Esc (in `compare_ui`): Delete or the
        // arrows mustn't act on the library hidden behind it.
        if self.dialog.is_some() || self.compare.is_some() {
            return;
        }
        use egui::Key;
        // Esc in a text box only leaves the box (the box itself cancels an edit); it
        // doesn't also close the preview, clear the selection or close a window.
        if self.typing && ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        // The mouse's side buttons go back and forward even while typing in the search box.
        let (side_back, side_fwd) = ctx.input(|i| (i.pointer.button_pressed(egui::PointerButton::Extra1), i.pointer.button_pressed(egui::PointerButton::Extra2)));
        let (alt_back, alt_fwd) = if ctx.wants_keyboard_input() {
            (false, false)
        } else {
            ctx.input(|i| (i.modifiers.alt && i.key_pressed(Key::ArrowLeft), i.modifiers.alt && i.key_pressed(Key::ArrowRight)))
        };
        if !self.has_floating_window() {
            if side_back || alt_back {
                return self.act(Action::NavBack);
            }
            if side_fwd || alt_fwd {
                return self.act(Action::NavForward);
            }
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        if self.lib.is_some() && !self.has_floating_window() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::K)) {
            return self.open_palette();
        }
        // The search box is in the top bar, which the preview hides: Ctrl+F leaves the preview for it.
        if self.lib.is_some() && self.viewer.is_some() && !self.has_floating_window() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
            return self.focus_search_box(true);
        }
        // ? (Shift+/ on most layouts, so read as typed text) or F1: the shortcuts window.
        let help = ctx.input(|i| i.key_pressed(Key::F1) || i.events.iter().any(|e| matches!(e, egui::Event::Text(t) if t == "?" || t == "？")));
        if help {
            self.show_shortcuts = !self.show_shortcuts;
            return;
        }
        // Floating windows capture keyboard shortcuts; Esc closes the topmost one.
        if self.has_floating_window() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                self.close_top_floating_window();
            }
            return;
        }
        // Close open toolbar / studio popovers on Esc before touching selection or viewer.
        if (self.filter_open || self.syntax_open || self.viewer_tags_open)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.filter_open = false;
            self.syntax_open = false;
            self.viewer_tags_open = false;
            return;
        }

        let (mods, select_all, delete, open, esc, left, right, up, down, undo, redo) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                i.modifiers,
                cmd && i.key_pressed(Key::A),
                i.key_pressed(Key::Delete),
                i.key_pressed(Key::Enter) || i.key_pressed(Key::Space),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                cmd && !i.modifiers.shift && i.key_pressed(Key::Z),
                cmd && (i.key_pressed(Key::Y) || (i.modifiers.shift && i.key_pressed(Key::Z))),
            )
        });

        // Undo / Redo works everywhere (grid AND preview/clip studio).
        if undo {
            self.act(Action::Undo);
            return;
        }
        if redo {
            self.act(Action::Redo);
            return;
        }

        // egui turns Ctrl+C/V into Copy/Paste events, and drops Ctrl+V entirely when
        // the clipboard holds files or an image, so also watch the physical V key.
        let v_down = key_down(0x56);
        let v_edge = v_down && !self.v_was_down && key_down(0x11);
        self.v_was_down = v_down;
        let (copy, paste) = ctx.input(|i| {
            (
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
                i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))),
            )
        });
        if copy && !self.selected.is_empty() {
            self.act(Action::CopyFiles);
        }
        if (paste || v_edge) && ctx.input(|i| i.focused) {
            self.act(Action::Paste);
        }

        if let Some(v) = &self.viewer {
            // egui drops the focus on Esc before this runs: Esc ends a clip's rename
            // and leaves the preview open.
            if esc && self.clip_ui.renaming.take().is_some() {
                return;
            }
            // Delete removes the clips selected in the list (with 復原).
            if delete && self.viewer_tab == ViewerTab::Clips && !self.clip_ui.sel.is_empty() {
                self.act(Action::DeleteClips(v.id.clone(), self.clip_ui.sel.iter().cloned().collect()));
                return;
            }
            let rating = ctx.input(|i| {
                [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5].iter().position(|k| !i.modifiers.command && i.key_pressed(*k))
            });
            if let Some(r) = rating {
                self.act(Action::SetRating(vec![v.id.clone()], r as u8));
            }
            if self.player.as_ref().is_some_and(|p| p.id == v.id) {
                self.media_keys(ctx, mods, esc);
                return;
            }
            let space = ctx.input(|i| i.key_pressed(Key::Space));
            if esc || open || space {
                self.act(Action::CloseViewer);
            }
            // A PDF pages first and moves to the next item past its last page;
            // Ctrl+arrow always changes item.
            let (page_up, page_down) = ctx.input(|i| (i.key_pressed(Key::PageUp), i.key_pressed(Key::PageDown)));
            if (left || up || page_up) && (mods.command || !self.pdf_step(-1)) {
                self.act(Action::ViewerStep(-1));
            }
            if (right || down || page_down) && (mods.command || !self.pdf_step(1)) {
                self.act(Action::ViewerStep(1));
            }
            return;
        }

        if select_all {
            self.act(Action::SelectAll);
        }
        let rating = ctx.input(|i| {
            [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5]
                .iter()
                .position(|k| !i.modifiers.command && i.key_pressed(*k))
        });
        if let (Some(r), false) = (rating, self.selected.is_empty()) {
            self.act(Action::SetRating(self.selected_ids(), r as u8));
        }
        if delete && !self.selected.is_empty() {
            if self.view == View::Trash {
                self.act(Action::ConfirmDeleteForever);
            } else {
                self.act(Action::TrashSelected);
            }
        }
        // Esc that ends a rename (egui has already taken the box's focus) cancels it
        // and keeps the selection.
        if esc && self.renaming.borrow_mut().take().is_none() {
            self.act(Action::ClearSelection);
        }
        if ctx.input(|i| i.key_pressed(Key::F2)) {
            match self.selected_ids().as_slice() {
                [] => {}
                [one] => self.act(Action::StartRename(one.clone(), false)),
                many => self.act(Action::BatchRename(many.to_vec())),
            }
        }
        let current = self
            .caret
            .as_ref()
            .or(self.anchor.as_ref())
            .and_then(|a| self.visible.iter().position(|id| id == a));
        if open {
            if let Some(i) = current {
                self.act(Action::OpenViewer(self.visible[i].clone()));
            }
        }
        let cols = self.grid_cols.max(1) as i64;
        let step = if left { -1 } else if right { 1 } else if up { -cols } else if down { cols } else { 0 };
        if step != 0 {
            self.arrow_step(step, mods);
        }
    }

    /// An arrow key in the grid: moves the caret `step` items (a row is
    /// `grid_cols`). With Shift the anchor stays and the range follows the caret.
    pub(super) fn arrow_step(&mut self, step: i64, mods: egui::Modifiers) {
        if self.visible.is_empty() {
            return;
        }
        let current = self.caret.as_ref().or(self.anchor.as_ref()).and_then(|a| self.visible.iter().position(|id| id == a));
        let next = match current {
            Some(i) => (i as i64 + step).clamp(0, self.visible.len() as i64 - 1) as usize,
            None => 0,
        };
        let id = self.visible[next].clone();
        let mods = if mods.shift { mods } else { egui::Modifiers::NONE };
        self.act(Action::Click(id.clone(), mods));
        self.scroll_to = Some(id);
    }

    /// Keys while a video or audio plays in the preview: an editor's, not the grid's.
    pub(super) fn media_keys(&mut self, ctx: &egui::Context, mods: egui::Modifiers, esc: bool) {
        use egui::Key;
        let k = |key: Key| ctx.input(|i| i.key_pressed(key));
        let plain = !mods.command && !mods.alt;
        let (left, right) = (k(Key::ArrowLeft), k(Key::ArrowRight));
        if esc {
            self.act(Action::CloseViewer);
            return;
        }
        // Another item: Ctrl+arrow or PageUp/PageDown. The up and down arrows
        // once did this too, and one stray press while marking a clip swapped
        // the video; they go through the clips now.
        let item_step = if (left && mods.command) || k(Key::PageUp) {
            -1
        } else if (right && mods.command) || k(Key::PageDown) {
            1
        } else {
            0
        };
        if item_step != 0 {
            self.act(Action::ViewerStep(item_step));
            return;
        }
        // The previous / next clip (↑ ↓ or [ ]), played; Y keeps a highlight
        // candidate and N deletes it, each going on to the next clip.
        let clip_step = if plain && (k(Key::ArrowUp) || k(Key::OpenBracket)) {
            -1
        } else if plain && (k(Key::ArrowDown) || k(Key::CloseBracket)) {
            1
        } else {
            0
        };
        let (keep, drop) = (plain && k(Key::Y), plain && k(Key::N));
        if clip_step != 0 || keep || drop {
            self.step_clip(clip_step, keep, drop);
            return;
        }
        let Some(p) = &mut self.player else { return };
        let mut jumped = None;
        if (left || right) && !mods.command {
            let secs = if mods.shift { 1.0 } else { 5.0 };
            let d = if left { -secs } else { secs };
            p.seek_by(d);
            jumped = Some(format!("{}{secs:.0}s", if left { "−" } else { "+" }));
        }
        let (prev_frame, next_frame) = (plain && k(Key::Comma), plain && k(Key::Period));
        if prev_frame || next_frame {
            p.pause();
            let f = p.frame_secs();
            p.seek_by(if prev_frame { -f } else { f });
            jumped = Some(if prev_frame { t!("−1 格").into() } else { t!("+1 格").into() });
        }
        // J / K / L as in editing programs: backwards and forwards, faster each press.
        let speed = |r: f64| if r < 0.0 { format!("◀◀ {}×", -r) } else { format!("▶ {r}×") };
        if plain && k(Key::J) {
            match p.backwards() {
                Some(r) => jumped = Some(speed(r)),
                None => {
                    p.seek_by(-5.0);
                    jumped = Some(t!("−5s（FFmpeg 播放引擎不能倒播）").into());
                }
            }
        }
        if plain && k(Key::K) {
            p.stop_and_reset();
        }
        if plain && k(Key::L) {
            let was_playing = p.is_playing() && p.rate() > 0.0;
            let r = p.faster();
            if was_playing && !p.can_change_rate() {
                jumped = Some(t!("FFmpeg 播放引擎不能變速（設定 →「預覽與播放」可改用 Media Foundation）").into());
            } else if r != 1.0 || was_playing {
                jumped = Some(speed(r));
            }
        }
        if plain && k(Key::Space) {
            p.toggle();
        }
        if plain && k(Key::Home) {
            p.seek(0.0);
            jumped = Some(t!("開頭").into());
        }
        if plain && k(Key::End) {
            p.seek((p.duration - p.frame_secs()).max(0.0));
            jumped = Some(t!("結尾").into());
        }
        let pos = p.position();
        let (id, duration, landscape) = (p.id.clone(), p.duration, p.has_frames() && p.is_landscape());
        // Each mark says so in the middle of the picture, so a press is seen to land.
        if plain && k(Key::I) {
            self.mark.0 = Some(pos);
            jumped = Some(t!("入點 {at}", at = crate::media::fmt_precise(pos)));
        }
        if plain && k(Key::O) {
            self.mark.1 = Some(pos);
            jumped = Some(t!("出點 {at}", at = crate::media::fmt_precise(pos)));
        }
        if plain && k(Key::Enter) && (self.mark.0.is_some() || self.mark.1.is_some()) {
            let (start, end) = clip_from_marks(self.mark, pos, duration);
            self.act(Action::AddClip(id, start, end, None));
            jumped = Some(t!("已加入片段").into());
        }
        if plain && k(Key::V) && landscape {
            self.crop_frame = if self.crop_frame.is_some() { None } else { Some(0.5) };
        }
        if let Some(text) = jumped {
            self.seek_flash = Some((text, self.now));
            ctx.request_repaint();
        }
    }

    /// Goes to the clip `dir` before or after the selected one (or the playhead),
    /// selects and plays it. With `keep` / `drop` the selected clip is first kept
    /// (a candidate becomes 精華 NN) or deleted, and the next one follows.
    pub(super) fn step_clip(&mut self, dir: i32, keep: bool, drop: bool) {
        let Some(p) = &self.player else { return };
        let (id, pos) = (p.id.clone(), p.position());
        let Some(clips) = self.lib.as_ref().and_then(|l| l.items.get(&id)).map(|it| it.clips.clone()) else { return };
        let current = (self.clip_ui.sel.len() == 1).then(|| self.clip_ui.sel.iter().next().cloned()).flatten();
        let dir = if (keep || drop) && dir == 0 { 1 } else { dir };
        let next = neighbour_clip(&clips, pos, current.as_deref(), dir).map(|n| clips[n].clone());
        if let Some(cid) = current.filter(|_| keep || drop) {
            if keep {
                self.act(Action::KeepClip(id.clone(), cid));
            } else {
                self.act(Action::DeleteClips(id.clone(), vec![cid]));
            }
        }
        let Some(c) = next else {
            if !keep && !drop {
                self.seek_flash = Some((t!("沒有其他片段").into(), self.now));
            }
            return;
        };
        self.clip_ui.sel = std::iter::once(c.id.clone()).collect();
        self.clip_ui.anchor = Some(c.id.clone());
        self.viewer_tab = ViewerTab::Clips;
        if let Some(p) = &mut self.player {
            p.play_range(c.start, c.end);
        }
        self.seek_flash = Some((c.name.clone(), self.now));
    }

}
