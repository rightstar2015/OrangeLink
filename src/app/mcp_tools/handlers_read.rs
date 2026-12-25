//! Read-only MCP tool handlers (`Access::Read`).

use super::validate::*;
use crate::app::{App, Criteria, View};
use crate::{
    mcp::ToolOutput,
    model::{Item, MediaKind, SavedFilter},
};
use base64::Engine;
use serde_json::{json, Value};

impl App {
    pub(super) fn mcp_dispatch_read(&mut self, name: &str, args: &Value) -> Option<ToolOutput> {
        let lib = self.lib.as_ref()?;
        let existing = |ids: &[String]| -> Vec<String> { ids.iter().filter(|id| lib.items.contains_key(*id)).cloned().collect() };
        Some(match name {
            "library_info" => {
                let live: Vec<&Item> = lib.items.values().filter(|i| !i.deleted).collect();
                let mut kinds = serde_json::Map::new();
                for k in MediaKind::ALL {
                    kinds.insert(format!("{k:?}").to_lowercase(), json!(live.iter().filter(|i| i.kind == k).count()));
                }
                let smart: Vec<Value> = lib
                    .meta
                    .smart_folders
                    .iter()
                    .filter(|s| !s.group)
                    .map(|s| json!({ "id": s.id, "name": s.name }))
                    .collect();
                ToolOutput::json(json!({
                    "name": lib.name(), "path": lib.root, "items": live.len(),
                    "in_trash": lib.items.values().filter(|i| i.deleted).count(),
                    "by_kind": kinds, "folders": lib.meta.folders.len(),
                    "tags": lib.tag_counts().len(), "smart_folders": smart,
                    "untagged": live.iter().filter(|i| i.tags.is_empty()).count(),
                    "missing_files": lib.missing.len(), "custom_fields": lib.meta.fields,
                }))
            }
            "search_items" => {
                let filter = SavedFilter {
                    search: str_arg(args, "query").unwrap_or_default().to_string(),
                    tags: strings(args, "tags"),
                    ext: str_arg(args, "ext").map(|e| e.trim_start_matches('.').to_lowercase()),
                    min_rating: args.get("min_rating").and_then(|v| v.as_u64()).unwrap_or(0).min(5) as u8,
                    color: str_arg(args, "color").and_then(parse_hex),
                    kind: parse_kind(args),
                    untagged: args.get("untagged").and_then(|v| v.as_bool()).unwrap_or(false),
                    ..Default::default()
                };
                let crit = Criteria::new(&filter);
                let smart = str_arg(args, "smart_folder_id").and_then(|id| lib.smart_folder(id)).map(|s| Criteria::for_library(&s.filter, lib));
                let folder = str_arg(args, "folder_id");
                let trash = args.get("include_trash").and_then(|v| v.as_bool()).unwrap_or(false);
                let mut hits: Vec<&Item> = lib
                    .items
                    .values()
                    .filter(|it| (trash || !it.deleted) && crit.matches(it))
                    .filter(|it| smart.as_ref().is_none_or(|s| s.matches(it)))
                    .filter(|it| folder.is_none_or(|f| it.folders.iter().any(|x| x == f)))
                    .collect();
                hits.sort_by(|a, b| b.added_at.cmp(&a.added_at).then(a.id.cmp(&b.id)));
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(50).clamp(1, 200) as usize;
                let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let items: Vec<Value> = hits.iter().skip(offset).take(limit).map(|it| summary(lib, it)).collect();
                ToolOutput::json(json!({ "total": hits.len(), "offset": offset, "items": items }))
            }
            "get_item" => {
                let Some(it) = str_arg(args, "id").and_then(|id| lib.items.get(id)) else {
                    return Some(ToolOutput::error("找不到這個 id"));
                };
                let mut v = summary(lib, it);
                v["path"] = json!(lib.file_path(it));
                v["linked_in_place"] = json!(it.source.is_some());
                v["annotation"] = json!(it.annotation);
                v["url"] = json!(it.url);
                v["palette"] = json!(it.palette.iter().map(|p| json!({ "color": hex(p.rgb), "ratio": p.ratio })).collect::<Vec<_>>());
                if let Some(fps) = it.fps {
                    v["fps"] = json!(fps);
                }
                if let Some(c) = &it.codec {
                    v["codec"] = json!(c);
                }
                if let Some(t) = &it.text {
                    v["text"] = json!(t.chars().take(4000).collect::<String>());
                }
                if !it.clips.is_empty() {
                    v["clips"] = json!(it.clips);
                }
                let related: Vec<Value> = lib.linked(&it.id).iter().map(|r| json!({ "id": r.id, "name": r.name, "kind": r.kind })).collect();
                if !related.is_empty() {
                    v["related"] = json!(related);
                }
                if !it.fields.is_empty() {
                    v["fields"] = json!(it.fields);
                }
                if matches!(it.kind, MediaKind::Video | MediaKind::Audio) {
                    v["subtitle_file"] = json!(lib.find_subtitle(&it.id));
                }
                v["missing_file"] = json!(lib.missing.contains(&it.id));
                ToolOutput::json(v)
            }
            "get_thumbnail" => {
                let Some(it) = str_arg(args, "id").and_then(|id| lib.items.get(id)) else {
                    return Some(ToolOutput::error("找不到這個 id"));
                };
                match std::fs::read(lib.thumb_path(&it.id)) {
                    Ok(bytes) => {
                        let mime = if bytes.starts_with(&[0xFF, 0xD8]) { "image/jpeg" } else { "image/png" };
                        let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
                        ToolOutput {
                            content: vec![
                                json!({ "type": "image", "data": data, "mimeType": mime }),
                                json!({ "type": "text", "text": format!("{}（{}）", it.name, it.kind.label()) }),
                            ],
                            is_error: false,
                        }
                    }
                    Err(_) => ToolOutput::error(format!("「{}」沒有縮圖（{}檔案）", it.name, it.kind.label())),
                }
            }
            "list_folders" => {
                let counts = lib.folder_counts();
                let folders: Vec<Value> = lib
                    .folder_flat()
                    .into_iter()
                    .map(|(id, name, depth)| {
                        let parent = lib.meta.folders.iter().find(|f| f.id == id).and_then(|f| f.parent.clone());
                        json!({ "id": id, "name": name, "depth": depth, "parent_id": parent, "items": counts.get(&id).copied().unwrap_or(0) })
                    })
                    .collect();
                ToolOutput::json(json!({ "folders": folders }))
            }
            "list_tags" => {
                let tags: Vec<Value> = lib.tag_counts().into_iter().map(|(t, n)| json!({ "tag": t, "count": n })).collect();
                let groups: Vec<Value> = lib.meta.tag_groups.iter().map(|g| json!({ "name": g.name, "tags": g.tags })).collect();
                ToolOutput::json(json!({ "tags": tags, "groups": groups }))
            }
            "select_items" => {
                let ids = existing(&strings(args, "ids"));
                if ids.is_empty() {
                    return Some(ToolOutput::error("沒有有效的 id"));
                }
                // Show everything so the selection is visible, then select.
                self.view = View::All;
                self.search.clear();
                self.tag_filter.clear();
                self.ext_filter.clear();
                self.min_rating = 0;
                self.color_filter = None;
                self.viewer = None;
                self.selected = ids.iter().cloned().collect();
                self.anchor = ids.first().cloned();
                self.scroll_to = ids.first().cloned();
                ToolOutput::text(format!("已在 OrangeLink 中選取 {} 個項目", ids.len()))
            }
            "list_smart_folders" => {
                let live: Vec<&Item> = lib.items.values().filter(|i| !i.deleted).collect();
                let folders: Vec<Value> = lib
                    .meta
                    .smart_folders
                    .iter()
                    .map(|s| {
                        let mut v = json!({ "id": s.id, "name": s.name, "group": s.group, "parent_id": s.parent });
                        if !s.group {
                            let c = Criteria::for_library(&s.filter, lib);
                            v["count"] = json!(live.iter().filter(|it| c.matches(it)).count());
                            // Only the conditions in use.
                            let full = serde_json::to_value(&s.filter).unwrap_or_default();
                            let blank = serde_json::to_value(SavedFilter::default()).unwrap_or_default();
                            let used: serde_json::Map<String, Value> = full
                                .as_object()
                                .into_iter()
                                .flatten()
                                .filter(|(k, val)| blank.get(k.as_str()) != Some(val))
                                .map(|(k, val)| (k.clone(), val.clone()))
                                .collect();
                            v["conditions"] = Value::Object(used);
                        }
                        v
                    })
                    .collect();
                ToolOutput::json(json!({ "smart_folders": folders }))
            }
            "get_signals" => {
                let Some(it) = str_arg(args, "id").and_then(|id| lib.items.get(id)) else {
                    return Some(ToolOutput::error("找不到這個 id"));
                };
                if !matches!(it.kind, MediaKind::Video | MediaKind::Audio) {
                    return Some(ToolOutput::error("只有影片和音訊有聊天和音量訊號"));
                }
                let duration = it.duration.unwrap_or(0.0);
                let chat = it
                    .chat_file()
                    .and_then(|f| crate::signals::read_chat(&f, &self.config.chat_keywords, duration));
                let loud: Option<Vec<f32>> = std::fs::read(crate::library::item_dir(&lib.root, &it.id).join("loudness.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
                if chat.is_none() && loud.is_none() {
                    return Some(ToolOutput::error("沒有聊天室紀錄（同名 .live_chat.json），音量也還沒分析；可以先呼叫 find_highlight_candidates 分析音量"));
                }
                let (curve, hits) = chat.as_ref().map_or((None, None), |(c, h)| (Some(c.as_slice()), Some(h)));
                let top = args.get("top").and_then(|v| v.as_u64()).unwrap_or(20).clamp(1, 100) as usize;
                let c = &self.config;
                let (before, after) = (c.highlight_before.max(0.0) as f64, c.highlight_after.max(0.0) as f64);
                let gap = (before + after).max(10.0) as usize;
                let peaks: Vec<Value> = crate::signals::peaks(curve, loud.as_deref(), gap, top)
                    .into_iter()
                    .map(|p| {
                        let (s, e) = ((p.at as f64 - before).max(0.0), p.at as f64 + after);
                        json!({ "time": p.at, "score": (p.score * 10.0).round() / 10.0, "suggested_start": s, "suggested_end": e,
                                "why": crate::signals::describe(curve, hits, loud.as_deref(), s, e) })
                    })
                    .collect();
                const BUCKET: usize = 30;
                let len = curve.map_or(0, |c| c.len()).max(loud.as_ref().map_or(0, |l| l.len()));
                let buckets: Vec<Value> = (0..len.div_ceil(BUCKET))
                    .map(|b| {
                        let r = b * BUCKET..((b + 1) * BUCKET).min(len);
                        let chat_sum = curve.map(|c| c[r.start.min(c.len())..r.end.min(c.len())].iter().sum::<f32>().round());
                        let loud_max = loud.as_ref().and_then(|l| l[r.start.min(l.len())..r.end.min(l.len())].iter().copied().reduce(f32::max));
                        json!({ "start": r.start, "chat": chat_sum, "loudness_lufs": loud_max })
                    })
                    .collect();
                ToolOutput::json(json!({
                    "id": it.id, "duration_sec": it.duration, "has_chat": chat.is_some(), "has_loudness": loud.is_some(),
                    "chat_keywords": self.config.chat_keywords, "peaks": peaks, "every_30s": buckets,
                }))
            }
            "get_subtitles" => {
                let Some(id) = str_arg(args, "id").filter(|id| lib.items.contains_key(*id)) else {
                    return Some(ToolOutput::error("找不到這個 id"));
                };
                let Some(path) = lib.find_subtitle(id) else {
                    return Some(ToolOutput::error("這個項目沒有找到同名的 .srt / .vtt 字幕檔"));
                };
                let q = str_arg(args, "query").map(str::to_lowercase);
                let cues: Vec<Value> = crate::media::read_text(&path, 16 << 20)
                    .map(|t| crate::media::parse_cues(&t))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|c| q.as_ref().is_none_or(|q| c.text.to_lowercase().contains(q)))
                    .take(2000)
                    .map(|c| json!({ "start": (c.start * 1000.0).round() / 1000.0, "end": (c.end * 1000.0).round() / 1000.0, "text": c.text }))
                    .collect();
                ToolOutput::json(json!({ "file": path, "cues": cues }))
            }
            "list_extensions" => {
                let list: Vec<Value> = self
                    .trusted_extensions()
                    .into_iter()
                    .map(|(_, m)| {
                        let actions: Vec<Value> = m
                            .actions
                            .iter()
                            .map(|a| {
                                json!({
                                    "id": a.id,
                                    "label": a.label,
                                    "returns": match a.returns {
                                        crate::extension::ActionReturns::Clips => "clips",
                                        crate::extension::ActionReturns::Render => "render",
                                    },
                                    "kinds": a.kinds.iter().map(|k| format!("{k:?}").to_lowercase()).collect::<Vec<_>>(),
                                    "min_duration_sec": a.min_duration,
                                })
                            })
                            .collect();
                        json!({ "id": m.id, "name": m.name, "version": m.version, "actions": actions })
                    })
                    .collect();
                ToolOutput::text(serde_json::to_string_pretty(&list).unwrap_or_default())
            }
            _ => return None,
        })
    }
}
