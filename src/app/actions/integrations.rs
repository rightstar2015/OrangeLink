//! Settings, theme, external apps, shell, NLE/Premiere, tool installs, extensions, and job actions.

use crate::app::*;

impl App {
    pub(super) fn apply_integrations(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::GrantMcp { files } => self.grant_mcp(files),
            Action::OpenPath(path) => {
                if let Err(e) = open::that_detached(&path) {
                    self.toast(t!("無法開啟：{e}", e));
                }
            }
            Action::RevealPath(path) => show_in_explorer(&path),
            Action::OpenExternal(id) => {
                self.mark_used(std::slice::from_ref(&id));
                if let Some(path) = self.item_path(&id) {
                    if let Err(e) = open::that_detached(&path) {
                        self.toast(t!("無法開啟：{e}", e));
                    }
                }
            }
            Action::ShellMenu(ids) => {
                let paths: Vec<PathBuf> = ids.iter().filter_map(|id| self.item_path(id)).filter(|p| p.is_file()).collect();
                if paths.is_empty() {
                    self.toast(t!("找不到原始檔案"));
                } else if let Err(e) = crate::shell_menu::show(&paths, ctx.style().visuals.dark_mode) {
                    crate::log::error("shell_menu", &e);
                    self.toast(t!("無法開啟 Windows 選單：{e}", e));
                } else if let Some(lib) = &mut self.lib {
                    // Delete or rename in that menu moves files away from the library.
                    lib.refresh_missing();
                }
            }
            Action::ShowInExplorer(id) => {
                if let Some(path) = self.item_path(&id) {
                    show_in_explorer(&path);
                }
            }
            Action::OpenSettings => self.show_settings = true,
            Action::ShowShortcuts => self.show_shortcuts = true,
            Action::SetThemePreset(preset) => {
                self.config.theme_preset = preset;
                self.config.custom_theme_id = None;
                self.theme_preview = None;
                self.apply_settings(ctx);
                self.config.save();
            }
            Action::SetCustomTheme(id) => {
                self.config.custom_theme_id = Some(id);
                self.theme_preview = None;
                self.apply_settings(ctx);
                self.config.save();
            }
            Action::ToggleDarkLight => {
                let dark = ctx.style().visuals.dark_mode;
                self.config.theme = if dark { ThemeSetting::Light } else { ThemeSetting::Dark };
                self.apply_settings(ctx);
                self.config.save();
            }
            Action::SetUiDensity(density) => {
                self.config.ui_density = density;
                self.apply_settings(ctx);
                self.config.save();
            }
            Action::SetViewMode(mode) => {
                self.config.view_mode = mode;
                self.config.save();
            }
            Action::ToggleCardOverlays => {
                self.config.show_card_overlays = !self.config.show_card_overlays;
                self.config.save();
            }
            Action::ShowUpdatePrompt => {
                if let Some(tag) = self.update.new_version().map(str::to_string) {
                    self.dialog = Some(Dialog::UpdatePrompt { tag });
                }
            }
            Action::OpenSettingsAt(page) => {
                self.config.settings_page = page;
                self.settings_search.clear();
                self.show_settings = true;
            }
            Action::InstallFfmpeg => match super::ytdlp_ui::winget_install("FFmpeg", "Gyan.FFmpeg") {
                Ok(()) => self.toast(t!("已開啟 FFmpeg 安裝視窗；裝好後重新開啟 OrangeLink，或到設定 →「工具」指定資料夾")),
                Err(e) => self.toast_error(e),
            },
            Action::OpenWith(app, ids) => {
                let Some(program) = self.config.external_apps.get(app).cloned() else { return };
                let paths: Vec<PathBuf> = {
                    let Some(lib) = &self.lib else { return };
                    ids.iter().filter_map(|id| lib.items.get(id)).map(|it| lib.file_path(it)).collect()
                };
                self.mark_used(&ids);
                if let Err(e) = crate::process::visible(&program.path).args(&paths).spawn() {
                    self.toast(t!("無法啟動 {program}：{e}", program = program.name, e));
                }
            }
            Action::ExportPremiereXml => {
                let ids = if self.selected.is_empty() { self.visible.clone() } else { self.selected_ids() };
                self.export_premiere_xml(ids);
            }
            Action::ExportPremiereXmlFor(ids) => self.export_premiere_xml(ids),
            Action::SendToNle { ids, clips } => {
                let Some(lib) = &self.lib else { return };
                let mut payloads = Vec::new();
                if !clips.is_empty() {
                    for (item_id, clip_id) in clips {
                        if let Some(it) = lib.items.get(&item_id) {
                            if let Some(c) = it.clips.iter().find(|c| c.id == clip_id) {
                                payloads.push(crate::nle::NleClipPayload::from_clip(lib, it, c));
                            }
                        }
                    }
                } else {
                    for id in &ids {
                        if let Some(it) = lib.items.get(id) {
                            if crate::premiere::is_exportable(lib, it) {
                                payloads.push(crate::nle::NleClipPayload::from_item(lib, it));
                            }
                        }
                    }
                }
                let target = self.config.nle_target;
                let req = crate::nle::NleRequest::new(target, self.config.nle_insert_mode, lib.name(), payloads);
                match crate::nle::send_request(&req) {
                    Ok(res) => {
                        if let Some(job) = &res.bridge_job {
                            crate::log::info("nle", format!("queued {} clip(s) -> {}", res.clip_count, job.display()));
                        }
                        let mut used: Vec<String> = req.clips.iter().map(|c| c.item_id.clone()).collect();
                        used.sort();
                        used.dedup();
                        self.mark_used(&used);
                        if let Some(py) = res.companion_script {
                            let label = py.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            self.toast_with(
                                format!("{}（{label}）", t!("已透過 NLE 橋接準備 {n} 個素材給 {nle}", n = res.clip_count, nle = res.target.label())),
                                t!("開啟輸出檔"),
                                Action::RevealPath(py),
                            );
                        } else if let Some(artifact) = res.artifact.filter(|_| !matches!(res.target, crate::nle::NleKind::PremierePro)) {
                            let btn = if res.target == crate::nle::NleKind::CapCut { t!("開啟草稿資料夾") } else { t!("開啟輸出檔") };
                            self.toast_with(
                                t!("已透過 NLE 橋接準備 {n} 個素材給 {nle}", n = res.clip_count, nle = res.target.label()),
                                btn,
                                Action::RevealPath(artifact),
                            );
                        } else {
                            self.toast_with(
                                t!("已傳送 {n} 個素材到 {nle} 橋接佇列", n = res.clip_count, nle = res.target.label()),
                                t!("開啟橋接資料夾"),
                                Action::OpenNleBridgeFolder,
                            );
                        }
                    }
                    Err(e) => self.toast(t!("傳送到剪輯軟體失敗：{e}", e)),
                }
            }
            Action::InstallPremiereCep => match crate::nle::write_premiere_cep_extension() {
                Ok(dir) => {
                    let _ = open::that_detached(&dir);
                    self.toast(t!("已產生 Premiere Pro CEP 擴充面板並開啟資料夾"));
                }
                Err(e) => self.toast(t!("無法產生 Premiere CEP 面板：{e}", e)),
            },
            Action::AutoInstallPremiereCep => {
                if self.cep_install_rx.is_some() {
                    return;
                }
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx = self.egui_ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(crate::nle::install_premiere_cep_to_adobe());
                    ctx.request_repaint();
                });
                self.cep_install_rx = Some(rx);
            }
            Action::OpenNleBridgeFolder => {
                let dir = crate::nle::bridge_dir();
                let _ = std::fs::create_dir_all(&dir);
                let _ = open::that_detached(&dir);
            }
            Action::OpenYtdlp => self.open_ytdlp(),
            Action::OpenWhisper(ids) => self.open_whisper(ids),
            Action::CancelJob(kind) => self.cancel_job(kind),
            Action::ShowJob(kind) => self.show_job(kind),
            Action::RunExtension { dir, action, ids } => self.run_extension(dir, action, ids),
            Action::AddExtension(dir) => self.add_extension(dir),
            Action::TrustExtensionAsk(dir) => self.ask_trust_extension(&dir),
            Action::RemoveExtension(dir) => self.remove_extension(&dir),
            Action::CheckExtension(dir) => self.check_extension(dir),
            Action::OpenExtensionUi(dir) => self.open_extension_ui(dir),
            Action::ReloadExtensions => {
                self.load_extensions();
                self.toast(t!("已重新讀取擴充"));
            }
            _ => unreachable!("routed to wrong actions handler"),
        }
    }
}
