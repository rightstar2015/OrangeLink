//! File-touching MCP tool handlers (`Access::Files`).

use super::validate::*;
use crate::app::{App, Confirmed, Dialog};
use crate::{mcp::ToolOutput, model::MediaKind};
use serde_json::{json, Value};

impl App {
    pub(super) fn mcp_dispatch_files(&mut self, name: &str, args: &Value) -> Option<ToolOutput> {
        let lib = self.lib.as_ref()?;
        let existing = |ids: &[String]| -> Vec<String> { ids.iter().filter(|id| lib.items.contains_key(*id)).cloned().collect() };
        Some(match name {
            "find_highlight_candidates" => {
                let ids: Vec<String> = existing(&strings(args, "ids"))
                    .into_iter()
                    .filter(|id| lib.items.get(id).is_some_and(|i| matches!(i.kind, MediaKind::Video | MediaKind::Audio)))
                    .collect();
                if ids.is_empty() {
                    return Some(ToolOutput::error("沒有可處理的影片或音訊"));
                }
                let n = ids.len();
                self.process_streams(ids);
                ToolOutput::text(format!("已把 {n} 個項目排入整場處理（背景工作，用 get_status 查看進度）。完成後用 get_item 查看 clips，名稱是「候選 01」等，note 是原因"))
            }
            "export_clip" => {
                let (Some(id), Some(cid)) = (str_arg(args, "id").map(str::to_string), str_arg(args, "clip_id").map(str::to_string)) else {
                    return Some(ToolOutput::error("需要 id 與 clip_id"));
                };
                let Some(it) = lib.items.get(&id) else { return Some(ToolOutput::error("找不到這個 id")) };
                let Some(clip) = it.clips.iter().find(|c| c.id == cid) else { return Some(ToolOutput::error("找不到這個片段")) };
                if self.ffmpeg_dir.is_none() {
                    return Some(ToolOutput::error("需要 FFmpeg 才能輸出片段"));
                }
                let presets = &self.config.export_presets;
                let wanted = str_arg(args, "preset").map(str::to_lowercase);
                let vertical = args.get("vertical").and_then(|v| v.as_bool()).unwrap_or(false);
                let picked = match (&wanted, vertical) {
                    (Some(w), _) => presets.iter().find(|p| p.name.to_lowercase() == *w).or_else(|| presets.iter().find(|p| p.name.to_lowercase().contains(w.as_str()))),
                    (None, true) => presets.iter().find(|p| p.shape == crate::config::ExportShape::Vertical),
                    (None, false) => presets.first(),
                };
                let Some(preset) = picked.cloned() else {
                    let names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
                    return Some(ToolOutput::error(format!("找不到這個預設組；可用的有：{}", names.join("、"))));
                };
                let (pname, cname) = (preset.name.clone(), clip.name.clone());
                self.export_clip(&id, &cid, preset);
                ToolOutput::text(format!("已把片段「{cname}」以「{pname}」加入輸出佇列（背景工作，用 get_status 查看進度）"))
            }
            "generate_subtitles" => {
                let ids: Vec<String> = existing(&strings(args, "ids"))
                    .into_iter()
                    .filter(|id| lib.items.get(id).is_some_and(|i| matches!(i.kind, MediaKind::Video | MediaKind::Audio)))
                    .collect();
                if ids.is_empty() {
                    return Some(ToolOutput::error("沒有可轉字幕的影片或音訊"));
                }
                let model = self.config.whisper_model.clone();
                if !crate::whisper::has_model(&model) {
                    return Some(ToolOutput::error(format!("還沒有 Whisper 模型（{model}）；請使用者在 OrangeLink 的「產生字幕」視窗下載")));
                }
                if !self.ffmpeg_dir.as_deref().is_some_and(crate::whisper::has_filter) {
                    return Some(ToolOutput::error("這個 FFmpeg 沒有 whisper 濾鏡，無法轉字幕"));
                }
                let n = ids.len();
                for id in ids {
                    self.queue_whisper(&id);
                }
                ToolOutput::text(format!("已把 {n} 個項目排入語音轉字幕（背景工作，用 get_status 查看進度）"))
            }
            "capture_frame" => {
                let Some(it) = str_arg(args, "id").and_then(|id| lib.items.get(id)) else {
                    return Some(ToolOutput::error("找不到這個 id"));
                };
                if it.kind != MediaKind::Video {
                    return Some(ToolOutput::error("只有影片可以擷取畫面"));
                }
                let Some(time) = args.get("time").and_then(|v| v.as_f64()) else {
                    return Some(ToolOutput::error("需要 time（秒，數字）"));
                };
                if let Err(e) = within_length(time, known_length(it.duration)) {
                    return Some(ToolOutput::error(e));
                }
                let id = it.id.clone();
                match self.capture_frame(&id, time) {
                    Ok(path) => ToolOutput::text(format!(
                        "開始擷取 {} 的畫面（背景執行），完成後會匯入：{}。用 get_status 查看是否完成。",
                        crate::media::fmt_precise(time),
                        path.display()
                    )),
                    Err(e) => ToolOutput::error(format!("擷取失敗：{e}")),
                }
            }
            "import_files" => {
                let home = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from);
                let paths = match resolve_import_paths(strings(args, "paths"), home.as_deref()) {
                    Ok(p) => p,
                    Err(e) => return Some(ToolOutput::error(e)),
                };
                if self.import_running() {
                    return Some(ToolOutput::error("目前有匯入正在進行，請稍後再試（用 get_status 查看是否完成）"));
                }
                if self.dialog.is_some() {
                    return Some(ToolOutput::error("OrangeLink 有對話框開著，請使用者關閉後再試"));
                }
                let link = args.get("link").and_then(|v| v.as_bool()).unwrap_or(true);
                let n = paths.len();
                // Text files are read into the library and can be read back: the
                // user says yes to each AI import.
                const SHOWN: usize = 8;
                let mut list: Vec<String> = paths.iter().take(SHOWN).map(|p| format!("• {}", p.display())).collect();
                if n > SHOWN {
                    list.push(format!("…還有 {} 個", n - SHOWN));
                }
                let how = if link { "保留在原位置" } else { "複製到資源庫" };
                self.dialog = Some(Dialog::Confirm {
                    message: format!("AI 助理要求匯入 {n} 個路徑（{how}）：\n{}\n\n只在你確實請 AI 匯入這些檔案時才按「確定」。", list.join("\n")),
                    on_yes: Confirmed::AiImport { paths, link },
                });
                self.egui_ctx.request_repaint();
                ToolOutput::text(format!("已請使用者在 OrangeLink 視窗確認匯入 {n} 個路徑（{how}）。確認後才會開始；用 get_status 查看是否完成，之後可用 search_items 查詢。"))
            }
            "run_extension" => {
                let (Some(ext_id), Some(act_id)) = (str_arg(args, "extension_id").map(str::to_string), str_arg(args, "action_id").map(str::to_string)) else {
                    return Some(ToolOutput::error("需要 extension_id 與 action_id"));
                };
                let Some((dir, action)) = self
                    .trusted_extensions()
                    .into_iter()
                    .find(|(_, m)| m.id == ext_id)
                    .and_then(|(d, m)| m.action(&act_id).map(|a| (d.to_path_buf(), a.clone())))
                else {
                    return Some(ToolOutput::error("找不到已信任且啟用的擴充套件或動作（先用 list_extensions 查詢）"));
                };
                let ids: Vec<String> = existing(&strings(args, "ids"))
                    .into_iter()
                    .filter(|id| lib.items.get(id).is_some_and(|it| action.applies(it.kind, it.duration)))
                    .collect();
                if ids.is_empty() {
                    return Some(ToolOutput::error("沒有符合這個擴充動作條件的項目"));
                }
                let n = ids.len();
                self.run_extension(dir, act_id.clone(), ids);
                ToolOutput::text(format!("已將 {n} 個項目排入擴充動作「{ext_id}/{act_id}」，用 get_status 查看進度"))
            }
            "send_to_nle" => {
                let Some(obj) = args.as_object() else {
                    return Some(ToolOutput::error("參數必須是 JSON 物件"));
                };
                let target = match obj.get("target") {
                    None => self.config.nle_target,
                    Some(v) => match v.as_str().and_then(crate::nle::NleKind::from_slug) {
                        Some(k) => k,
                        None => return Some(ToolOutput::error("target 必須是 premiere、resolve、after_effects、capcut 或 fcp7_xml")),
                    },
                };
                let mode = match obj.get("mode") {
                    None => self.config.nle_insert_mode,
                    Some(v) => match v.as_str().and_then(crate::nle::InsertMode::from_slug) {
                        Some(m) => m,
                        None => return Some(ToolOutput::error("mode 必須是 playhead、append 或 bin")),
                    },
                };
                let seq_name = match obj.get("sequence_name") {
                    None => lib.name().to_string(),
                    Some(v) => match v.as_str().and_then(|s| clean_text(s, NAME_MAX)) {
                        Some(s) => s,
                        None => return Some(ToolOutput::error("sequence_name 不能為空白且必須是字串")),
                    },
                };
                let mut payloads = Vec::new();
                if let Some(clips_val) = obj.get("clips") {
                    let Some(arr) = clips_val.as_array() else {
                        return Some(ToolOutput::error("clips 必須是陣列"));
                    };
                    if arr.len() > 200 {
                        return Some(ToolOutput::error("單次最多傳送 200 個片段"));
                    }
                    for entry in arr {
                        let Some(eobj) = entry.as_object() else {
                            return Some(ToolOutput::error("clips 的每一筆必須是物件 { id, clip_id }"));
                        };
                        let Some(item_id) = eobj.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                            return Some(ToolOutput::error("clips 缺少有效的 id"));
                        };
                        let Some(clip_id) = eobj.get("clip_id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                            return Some(ToolOutput::error("clips 缺少有效的 clip_id"));
                        };
                        let Some(it) = lib.items.get(item_id) else {
                            return Some(ToolOutput::error(format!("找不到項目 id：{item_id}")));
                        };
                        if !crate::premiere::is_exportable(lib, it) {
                            return Some(ToolOutput::error(format!("項目 {item_id} 無法匯出到剪輯軟體（非媒體、在垃圾桶或原始檔遺失）")));
                        }
                        let Some(clip) = it.clips.iter().find(|c| c.id == clip_id) else {
                            return Some(ToolOutput::error(format!("在項目 {item_id} 上找不到片段 {clip_id}")));
                        };
                        payloads.push(crate::nle::NleClipPayload::from_clip(lib, it, clip));
                    }
                }
                if let Some(ids_val) = obj.get("ids") {
                    let Some(arr) = ids_val.as_array() else {
                        return Some(ToolOutput::error("ids 必須是字串陣列"));
                    };
                    if payloads.len() + arr.len() > 200 {
                        return Some(ToolOutput::error("單次最多傳送 200 個項目"));
                    }
                    for v in arr {
                        let Some(item_id) = v.as_str().filter(|s| !s.is_empty()) else {
                            return Some(ToolOutput::error("ids 含有非字串或空白的 id"));
                        };
                        let Some(it) = lib.items.get(item_id) else {
                            return Some(ToolOutput::error(format!("找不到項目 id：{item_id}")));
                        };
                        if !crate::premiere::is_exportable(lib, it) {
                            return Some(ToolOutput::error(format!("項目 {item_id} 無法匯出到剪輯軟體（非媒體、在垃圾桶或原始檔遺失）")));
                        }
                        payloads.push(crate::nle::NleClipPayload::from_item(lib, it));
                    }
                }
                if payloads.is_empty() {
                    return Some(ToolOutput::error("請在 ids 或 clips 至少提供一個有效項目或片段"));
                }
                let req = crate::nle::NleRequest::new(target, mode, seq_name, payloads);
                match crate::nle::send_request(&req) {
                    Ok(res) => {
                        let mut used: Vec<String> = req.clips.iter().map(|c| c.item_id.clone()).collect();
                        used.sort();
                        used.dedup();
                        self.mark_used(&used);
                        ToolOutput::json(json!({
                            "target": res.target.slug(),
                            "clip_count": res.clip_count,
                            "bridge_job": res.bridge_job,
                            "artifact": res.artifact,
                            "companion_script": res.companion_script,
                        }))
                    }
                    Err(e) => ToolOutput::error(format!("傳送到剪輯軟體失敗：{e}")),
                }
            }
            _ => return None,
        })
    }
}
