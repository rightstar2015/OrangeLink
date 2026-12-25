//! Local services (MCP, WebClip, global hotkey), update checks, and CEP installer polling.

use super::*;

impl App {

    /// Starts, restarts or stops the MCP server to match the settings.
    pub fn sync_mcp(&mut self) {
        self.update_log_secrets();
        if self.config.mcp_enabled && self.config.mcp_token.is_empty() {
            self.config.mcp_token = crate::webclip::new_token();
            self.config.save();
        }
        let c = &self.config;
        let want = c.mcp_enabled.then(|| (c.mcp_port, c.mcp_token.clone()));
        let ctx = self.egui_ctx.clone();
        // The old server is dropped first: that unblocks it and frees the port.
        self.mcp.sync(
            want,
            |m| (m.port, m.token.clone()),
            |(port, token)| {
                crate::mcp::McpServer::start(port, token, ctx, mcp_tools::tool_defs()).map_err(|e| t!("無法在連接埠 {port} 啟動：{e}", port, e))
            },
        );
    }

    /// Starts, restarts or stops the browser extension receiver to match the settings.
    pub(super) fn update_log_secrets(&self) {
        crate::log::set_secrets([self.config.mcp_token.clone(), self.config.webclip_token.clone()]);
    }

    pub fn sync_webclip(&mut self) {
        self.update_log_secrets();
        if self.config.webclip_enabled && self.config.webclip_token.is_empty() {
            self.config.webclip_token = crate::webclip::new_token();
            self.config.save();
        }
        let c = &self.config;
        let want = c.webclip_enabled.then(|| (c.webclip_port, c.webclip_token.clone()));
        let ctx = self.egui_ctx.clone();
        // The old server is dropped first: that unblocks it and frees the port.
        self.web.sync(
            want,
            |w| (w.port, w.token.clone()),
            |(port, token)| crate::webclip::WebServer::start(port, token, ctx).map_err(|e| t!("無法在連接埠 {port} 啟動：{e}", port, e)),
        );
    }

    pub fn sync_hotkey(&mut self) {
        let c = &self.config;
        let want = c.hotkey_enabled.then(|| c.hotkey.trim().to_string());
        let ctx = self.egui_ctx.clone();
        // The old shortcut is unregistered before the new one is registered.
        self.hotkey.sync(
            want,
            |(spec, _)| spec.clone(),
            |spec| match crate::hotkey::Hotkey::register(&spec, move || ctx.request_repaint()) {
                Ok(h) => Ok((spec, h)),
                Err(e) => {
                    crate::log::error("hotkey", &e);
                    Err(e)
                }
            },
        );
    }

    /// The shortcut was pressed: window to the front, search box focused, text selected
    /// so typing replaces it.
    pub(super) fn poll_hotkey(&mut self, ctx: &egui::Context) {
        if !self.hotkey.running().is_some_and(|(_, h)| h.take()) {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.summoned = true;
        self.focus_search_box(false);
        self.selected.clear();
        self.anchor = None;
    }

    /// Asks for the search box to be focused. The preview hides the top bar, so
    /// it is closed first; otherwise the request would wait until it closed.
    pub(super) fn focus_search_box(&mut self, scroll_back: bool) {
        if self.viewer.is_some() {
            self.close_viewer(scroll_back);
        }
        self.focus_search = true;
    }

    /// Enter in the search box: the selection, or else the first result, onto the
    /// clipboard as files (paste into Premiere's project panel or Explorer).
    pub fn copy_search_result(&mut self, ctx: &egui::Context) {
        let ids = if self.selected.is_empty() { self.visible.first().cloned().into_iter().collect() } else { self.selected_ids() };
        let Some(lib) = &self.lib else { return };
        let paths: Vec<PathBuf> = ids.iter().filter_map(|id| lib.items.get(id)).map(|it| lib.file_path(it)).filter(|p| p.is_file()).collect();
        if paths.is_empty() {
            self.toast(t!("沒有符合的素材"));
            return;
        }
        if crate::clipboard::copy_files(&paths) {
            self.mark_used(&ids);
            let name = paths[0].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            self.toast(if paths.len() == 1 { t!("已複製「{name}」", name) } else { t!("已複製 {n} 個檔案", n = paths.len()) });
            self.send_back(ctx);
        }
    }

    /// After a shortcut search, back to the program the user came from.
    pub fn send_back(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.summoned) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    }

    pub(super) fn process_mcp_calls(&mut self) {
        let Some(server) = self.mcp.running() else { return };
        let calls: Vec<crate::mcp::McpCall> = server.rx.try_iter().collect();
        for call in calls {
            // A tool that panics answers with an error instead of closing the window.
            let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.mcp_call(&call.name, &call.args))).unwrap_or_else(|p| {
                let why = p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_default();
                crate::log::error("mcp", format!("{} 發生內部錯誤：{why}", call.name));
                crate::mcp::ToolOutput::error(t!("OrangeLink 執行 {call} 時發生內部錯誤（詳見記錄）", call = call.name))
            });
            let _ = call.reply.send(out);
        }
    }
}


/// Checking for a newer version on GitHub Releases.
///
/// ```text
///   Checking ──nothing newer, or no answer──▶ Latest
///      └──newer release───────▶ Available (asks user to open GitHub Releases)
/// ```
pub enum UpdateState {
    Checking(Receiver<Option<crate::update::Release>>),
    /// This is the newest version (or the check could not tell).
    Latest,
    /// A newer release is published on GitHub Releases for manual download.
    Available { release: crate::update::Release },
}

impl UpdateState {
    /// The newer version's tag, when one is available.
    pub fn new_version(&self) -> Option<&str> {
        match self {
            UpdateState::Available { release } => Some(&release.tag),
            UpdateState::Checking(_) | UpdateState::Latest => None,
        }
    }
}

impl App {
    /// The check started with the app came back.
    pub(super) fn poll_cep_install(&mut self) {
        let Some(rx) = &self.cep_install_rx else { return };
        let reply = state::poll(rx);
        if matches!(reply, Reply::Pending) {
            return;
        }
        self.cep_install_rx = None;
        match reply {
            Reply::Done(Ok(report)) => {
                let _ = open::that_detached(&report.dir);
                if report.debug_mode_ok {
                    self.toast(t!("已一鍵安裝 Premiere Pro CEP 面板並啟用 PlayerDebugMode，重開 Premiere 即可使用"));
                } else {
                    let keys = report.failed_keys.join(", ");
                    self.toast_error(t!("已安裝 Premiere Pro CEP 面板，但無法寫入 PlayerDebugMode 登錄檔（{keys}），請檢查權限或防毒設定", keys));
                }
            }
            Reply::Done(Err(e)) => self.toast_error(t!("無法自動安裝 Premiere CEP 面板：{e}", e)),
            Reply::Lost => self.toast_error(crate::i18n::tr(state::LOST)),
            Reply::Pending => {}
        }
    }

    pub(super) fn poll_update_check(&mut self) {
        let UpdateState::Checking(rx) = &self.update else { return };
        let found = match state::poll(rx) {
            Reply::Pending => return,
            Reply::Done(found) => found,
            // The checking thread ended without an answer: nothing to offer.
            Reply::Lost => None,
        };
        let prompt_tag = found.as_ref().map(|r| r.tag.clone());
        self.update = match found {
            Some(release) => UpdateState::Available { release },
            None => UpdateState::Latest,
        };
        let skipped = self.config.skipped_update.as_deref();
        if let Some(tag) = prompt_tag.filter(|tag| self.config.auto_update && skipped != Some(tag.as_str())) {
            if self.dialog.is_none() {
                self.dialog = Some(Dialog::UpdatePrompt { tag });
            } else {
                self.toast_with(t!("偵測到 GitHub 上有新版本 {tag}", tag), t!("查看更新"), Action::ShowUpdatePrompt);
            }
        }
    }
}

/// Says in the log which FFmpeg is used, and when the one set by hand isn't usable.
pub(super) fn log_ffmpeg_choice(wanted: Option<&std::path::Path>, found: Option<&std::path::Path>) {
    match (wanted, found) {
        (Some(w), Some(f)) if w != f => crate::log::error("ffmpeg", format!("設定的 FFmpeg 資料夾 {} 找不到 ffmpeg，改用 {}", w.display(), f.display())),
        (Some(w), None) => crate::log::error("ffmpeg", format!("設定的 FFmpeg 資料夾 {} 找不到 ffmpeg，也沒有其他可用的 FFmpeg", w.display())),
        (None, None) => crate::log::info("ffmpeg", "找不到 FFmpeg，影片縮圖與播放無法使用"),
        (_, Some(f)) => crate::log::info("ffmpeg", format!("使用 {}", f.display())),
    }
}

