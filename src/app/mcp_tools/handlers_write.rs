//! Library-record mutating MCP tool handlers (`Access::Write`).

use super::validate::*;
use crate::app::{App, View};
use crate::{
    mcp::ToolOutput,
    model::{MediaKind, SavedFilter},
};
use serde_json::Value;

impl App {
    pub(super) fn mcp_dispatch_write(&mut self, name: &str, args: &Value) -> Option<ToolOutput> {
        let lib = self.lib.as_ref()?;
        let existing = |ids: &[String]| -> Vec<String> { ids.iter().filter(|id| lib.items.contains_key(*id)).cloned().collect() };
        Some(match name {
            "add_tags" | "remove_tags" => {
                let ids = existing(&strings(args, "ids"));
                let asked = strings(args, "tags");
                let mut tags: Vec<String> = Vec::new();
                for t in asked.iter().filter_map(|t| clean_text(t, TAG_MAX)) {
                    if !tags.contains(&t) {
                        tags.push(t);
                    }
                }
                if ids.is_empty() || tags.is_empty() {
                    return Some(ToolOutput::error("需要 ids 與 tags（標籤不能只有空白或控制字元）"));
                }
                let add = name == "add_tags";
                self.edit_items(&ids, |it| {
                    for t in &tags {
                        if add && !it.tags.contains(t) {
                            it.tags.push(t.clone());
                        } else if !add {
                            it.tags.retain(|x| x != t);
                        }
                    }
                    // A tag stored before cleaning came in, asked for as it is.
                    if !add {
                        it.tags.retain(|x| !asked.contains(x));
                    }
                });
                let verb = if add { "加上" } else { "移除" };
                ToolOutput::text(format!("已為 {} 個項目{verb}標籤：{}", ids.len(), tags.join("、")))
            }
            "set_rating" => {
                let ids = existing(&strings(args, "ids"));
                let rating = match rating_arg(args.get("rating")) {
                    Ok(r) => r,
                    Err(e) => return Some(ToolOutput::error(e)),
                };
                if ids.is_empty() {
                    return Some(ToolOutput::error("沒有有效的 id"));
                }
                self.edit_items(&ids, |it| it.rating = rating);
                ToolOutput::text(format!("已將 {} 個項目評為 {rating} 星", ids.len()))
            }
            "add_clip" => {
                let Some(it) = str_arg(args, "id").and_then(|id| lib.items.get(id)) else {
                    return Some(ToolOutput::error("找不到這個 id"));
                };
                if !matches!(it.kind, MediaKind::Video | MediaKind::Audio) {
                    return Some(ToolOutput::error("只有影片和音訊可以標記片段"));
                }
                let num = |k: &str| args.get(k).and_then(|v| v.as_f64());
                let (Some(a), Some(b)) = (num("start"), num("end")) else {
                    return Some(ToolOutput::error("需要 start 與 end（秒）"));
                };
                let max = known_length(it.duration);
                if a > b {
                    return Some(ToolOutput::error("start 要小於 end"));
                }
                let (start, end) = (a, b);
                if let Err(e) = within_length(start, max).and(within_length(end, max)) {
                    return Some(ToolOutput::error(e));
                }
                if end - start < 0.05 {
                    return Some(ToolOutput::error("片段太短"));
                }
                let id = it.id.clone();
                let clip = crate::model::Clip {
                    id: crate::model::new_id(),
                    name: str_arg(args, "name").and_then(|n| clean_text(n, NAME_MAX)).unwrap_or_else(|| format!("片段 {}", it.clips.len() + 1)),
                    start,
                    end,
                    ..Default::default()
                };
                let (cid, name) = (clip.id.clone(), clip.name.clone());
                self.edit_items(&[id], |it| it.clips.push(clip.clone()));
                ToolOutput::text(format!("已加入片段「{name}」（clip_id: {cid}）"))
            }
            "delete_clip" => {
                let (Some(id), Some(cid)) = (str_arg(args, "id").map(str::to_string), str_arg(args, "clip_id").map(str::to_string)) else {
                    return Some(ToolOutput::error("需要 id 與 clip_id"));
                };
                if !lib.items.get(&id).is_some_and(|it| it.clips.iter().any(|c| c.id == cid)) {
                    return Some(ToolOutput::error("找不到這個片段"));
                }
                self.edit_items(&[id], |it| it.clips.retain(|c| c.id != cid));
                ToolOutput::text("已刪除片段")
            }
            "set_fields" => {
                let ids = existing(&strings(args, "ids"));
                let Some(fields) = args.get("fields").and_then(|f| f.as_object()) else {
                    return Some(ToolOutput::error("需要 fields 物件"));
                };
                let mut pairs = Vec::with_capacity(fields.len());
                for (k, v) in fields {
                    let Some(key) = clean_text(k, TAG_MAX) else {
                        return Some(ToolOutput::error("欄位名稱不能只有空白或控制字元"));
                    };
                    let Some(raw) = v.as_str() else {
                        return Some(ToolOutput::error("fields 的每個值都必須是字串"));
                    };
                    let val = if raw.trim().is_empty() {
                        String::new()
                    } else {
                        let Some(cleaned) = clean_text(raw, NAME_MAX) else {
                            return Some(ToolOutput::error("欄位值不能只含控制字元"));
                        };
                        cleaned
                    };
                    pairs.push((key, val));
                }
                if ids.is_empty() || pairs.is_empty() {
                    return Some(ToolOutput::error("沒有可更新的項目或欄位"));
                }
                if let Some(lib) = &mut self.lib {
                    for (k, _) in &pairs {
                        lib.add_field(k);
                    }
                }
                self.edit_items(&ids, |it| {
                    for (k, v) in &pairs {
                        if v.is_empty() {
                            it.fields.remove(k);
                        } else {
                            it.fields.insert(k.clone(), v.clone());
                        }
                    }
                });
                ToolOutput::text(format!("已更新 {} 個項目的自訂欄位", ids.len()))
            }
            "set_annotation" => {
                let Some(id) = str_arg(args, "id").filter(|id| lib.items.contains_key(*id)).map(str::to_string) else {
                    return Some(ToolOutput::error("找不到這個 id"));
                };
                let Some(text) = str_arg(args, "text").map(clean_note) else {
                    return Some(ToolOutput::error("需要 text 字串"));
                };
                let append = args.get("append").and_then(|v| v.as_bool()).unwrap_or(false);
                let old = if append { lib.items[&id].annotation.chars().count() + 1 } else { 0 };
                if old + text.chars().count() > ANNOTATION_MAX {
                    return Some(ToolOutput::error(format!("註解最多 {ANNOTATION_MAX} 個字")));
                }
                self.edit_items(&[id], |it| {
                    if append && !it.annotation.is_empty() {
                        it.annotation.push('\n');
                        it.annotation.push_str(&text);
                    } else {
                        it.annotation = text.clone();
                    }
                });
                ToolOutput::text("已更新註解")
            }
            "rename_item" => {
                let (Some(id), Some(new)) = (str_arg(args, "id").map(str::to_string), str_arg(args, "name").and_then(|n| clean_text(n, NAME_MAX))) else {
                    return Some(ToolOutput::error("需要 id 與 name（名稱不能只有空白或控制字元）"));
                };
                if !lib.items.contains_key(&id) {
                    return Some(ToolOutput::error("找不到這個 id"));
                }
                self.edit_items(&[id], |it| it.name = new.clone());
                ToolOutput::text(format!("已重新命名為「{new}」"))
            }
            "create_folder" => {
                let Some(fname) = str_arg(args, "name").and_then(|n| clean_text(n, NAME_MAX)) else {
                    return Some(ToolOutput::error("需要 name（名稱不能只有空白或控制字元）"));
                };
                let parent = str_arg(args, "parent_id").filter(|p| lib.folder_name(p).is_some()).map(str::to_string);
                let Some(lib) = self.lib.as_mut() else {
                    return Some(ToolOutput::error("尚未開啟資源庫"));
                };
                let id = lib.add_folder(&fname, parent);
                ToolOutput::text(format!("已建立資料夾「{fname}」\nfolder_id: {id}"))
            }
            "rename_folder" | "delete_empty_folder" => {
                let Some(folder) = str_arg(args, "folder_id").filter(|f| lib.folder_name(f).is_some()).map(str::to_string) else {
                    return Some(ToolOutput::error("找不到這個 folder_id（用 list_folders 查詢）"));
                };
                let old = lib.folder_name(&folder).unwrap_or_default().to_string();
                if name == "rename_folder" {
                    let Some(new) = str_arg(args, "name").and_then(|n| clean_text(n, NAME_MAX)) else {
                        return Some(ToolOutput::error("需要 name（名稱不能只有空白或控制字元）"));
                    };
                    let Some(lib) = self.lib.as_mut() else {
                        return Some(ToolOutput::error("尚未開啟資源庫"));
                    };
                    lib.rename_folder(&folder, &new);
                    return Some(ToolOutput::text(format!("已將資料夾「{old}」重新命名為「{new}」")));
                }
                let used = lib.items.values().any(|i| i.folders.contains(&folder));
                let has_children = !lib.child_folders(Some(&folder)).is_empty();
                if used || has_children {
                    return Some(ToolOutput::error(format!("資料夾「{old}」不是空的（有項目或子資料夾），不會刪除")));
                }
                let Some(lib) = self.lib.as_mut() else {
                    return Some(ToolOutput::error("尚未開啟資源庫"));
                };
                lib.delete_folder(&folder);
                if self.view == View::Folder(folder) {
                    self.view = View::All;
                }
                ToolOutput::text(format!("已刪除空資料夾「{old}」"))
            }
            "add_to_folder" | "remove_from_folder" => {
                let ids = existing(&strings(args, "ids"));
                if ids.is_empty() {
                    return Some(ToolOutput::error("沒有有效的 id"));
                }
                let Some(folder) = str_arg(args, "folder_id").filter(|f| lib.folder_name(f).is_some()).map(str::to_string) else {
                    return Some(ToolOutput::error("找不到這個 folder_id（用 list_folders 查詢）"));
                };
                let fname = lib.folder_name(&folder).unwrap_or_default().to_string();
                let add = name == "add_to_folder";
                self.edit_items(&ids, |it| {
                    if add && !it.folders.contains(&folder) {
                        it.folders.push(folder.clone());
                    } else if !add {
                        it.folders.retain(|f| *f != folder);
                    }
                });
                let verb = if add { "加入" } else { "移出" };
                ToolOutput::text(format!("已將 {} 個項目{verb}「{fname}」", ids.len()))
            }
            "create_smart_folder" => {
                let Some(sname) = str_arg(args, "name").and_then(|n| clean_text(n, NAME_MAX)) else {
                    return Some(ToolOutput::error("需要 name（名稱不能只有空白或控制字元）"));
                };
                let filter = SavedFilter {
                    search: str_arg(args, "query").unwrap_or_default().to_string(),
                    tags: strings(args, "tags"),
                    kind: parse_kind(args),
                    min_rating: args.get("min_rating").and_then(|v| v.as_u64()).unwrap_or(0).min(5) as u8,
                    ..Default::default()
                };
                if filter.is_empty() {
                    return Some(ToolOutput::error("至少需要一個條件（query、tags、kind 或 min_rating）"));
                }
                let parent = str_arg(args, "parent_id").filter(|p| lib.smart_folder(p).is_some_and(|s| s.group)).map(str::to_string);
                let Some(lib) = self.lib.as_mut() else {
                    return Some(ToolOutput::error("尚未開啟資源庫"));
                };
                let id = lib.add_smart_folder(&sname, filter, parent, false);
                ToolOutput::text(format!("已建立智慧資料夾「{sname}」\nsmart_folder_id: {id}"))
            }
            "batch_update_items" => {
                let Some(arr) = args.get("updates").and_then(|v| v.as_array()) else {
                    return Some(ToolOutput::error("需要 updates 陣列"));
                };
                if arr.is_empty() || arr.len() > 200 {
                    return Some(ToolOutput::error("updates 需要 1 到 200 筆項目"));
                }
                struct ItemPatch {
                    id: String,
                    name: Option<String>,
                    rating: Option<u8>,
                    add_tags: Vec<String>,
                    remove_tags: Vec<String>,
                    annotation: Option<String>,
                    fields: Vec<(String, String)>,
                }
                let mut patches = Vec::with_capacity(arr.len());
                for (idx, entry) in arr.iter().enumerate() {
                    let Some(obj) = entry.as_object() else {
                        return Some(ToolOutput::error(format!("第 {} 筆不是物件", idx + 1)));
                    };
                    let Some(id) = obj.get("id").and_then(|v| v.as_str()).filter(|id| lib.items.contains_key(*id)).map(str::to_string) else {
                        return Some(ToolOutput::error(format!("第 {} 筆找不到這個 id", idx + 1)));
                    };
                    let name = match obj.get("name") {
                        None => None,
                        Some(v) => match v.as_str().and_then(|s| clean_text(s, NAME_MAX)) {
                            Some(n) => Some(n),
                            None => return Some(ToolOutput::error(format!("第 {} 筆的 name 無效", idx + 1))),
                        },
                    };
                    let rating = match obj.get("rating") {
                        None => None,
                        Some(v) => match rating_arg(Some(v)) {
                            Ok(r) => Some(r),
                            Err(e) => return Some(ToolOutput::error(format!("第 {} 筆：{e}", idx + 1))),
                        },
                    };
                    let parse_tags = |key: &str| -> Result<Vec<String>, String> {
                        match obj.get(key) {
                            None => Ok(Vec::new()),
                            Some(v) => {
                                let Some(list) = v.as_array() else {
                                    return Err(format!("第 {} 筆的 {key} 必須是字串陣列", idx + 1));
                                };
                                let mut out = Vec::new();
                                for t in list {
                                    let Some(s) = t.as_str().and_then(|s| clean_text(s, TAG_MAX)) else {
                                        return Err(format!("第 {} 筆的 {key} 含無效標籤", idx + 1));
                                    };
                                    out.push(s);
                                }
                                Ok(out)
                            }
                        }
                    };
                    let add_tags = match parse_tags("add_tags") {
                        Ok(v) => v,
                        Err(e) => return Some(ToolOutput::error(e)),
                    };
                    let remove_tags = match parse_tags("remove_tags") {
                        Ok(v) => v,
                        Err(e) => return Some(ToolOutput::error(e)),
                    };
                    let annotation = match obj.get("annotation") {
                        None => None,
                        Some(v) => match v.as_str().map(clean_note) {
                            Some(n) if n.chars().count() <= ANNOTATION_MAX => Some(n),
                            _ => return Some(ToolOutput::error(format!("第 {} 筆的 annotation 無效或過長", idx + 1))),
                        },
                    };
                    let mut fields = Vec::new();
                    if let Some(fv) = obj.get("fields") {
                        let Some(fobj) = fv.as_object() else {
                            return Some(ToolOutput::error(format!("第 {} 筆的 fields 必須是物件", idx + 1)));
                        };
                        for (k, v) in fobj {
                            let Some(key) = clean_text(k, NAME_MAX) else {
                                return Some(ToolOutput::error(format!("第 {} 筆含無效欄位名稱", idx + 1)));
                            };
                            let Some(val) = v.as_str().map(clean_note) else {
                                return Some(ToolOutput::error(format!("第 {} 筆的欄位「{key}」值必須是字串", idx + 1)));
                            };
                            if val.chars().count() > ANNOTATION_MAX {
                                return Some(ToolOutput::error(format!("第 {} 筆的欄位「{key}」值過長", idx + 1)));
                            }
                            fields.push((key, val));
                        }
                    }
                    patches.push(ItemPatch { id, name, rating, add_tags, remove_tags, annotation, fields });
                }
                if let Some(lib) = &mut self.lib {
                    for p in &patches {
                        for (k, _) in &p.fields {
                            lib.add_field(k);
                        }
                    }
                }
                let ids: Vec<String> = patches.iter().map(|p| p.id.clone()).collect();
                let by_id: std::collections::HashMap<String, ItemPatch> = patches.into_iter().map(|p| (p.id.clone(), p)).collect();
                let count = ids.len();
                self.edit_items(&ids, |it| {
                    if let Some(p) = by_id.get(&it.id) {
                        if let Some(n) = &p.name {
                            it.name = n.clone();
                        }
                        if let Some(r) = p.rating {
                            it.rating = r;
                        }
                        for t in &p.add_tags {
                            if !it.tags.contains(t) {
                                it.tags.push(t.clone());
                            }
                        }
                        if !p.remove_tags.is_empty() {
                            it.tags.retain(|t| !p.remove_tags.contains(t));
                        }
                        if let Some(a) = &p.annotation {
                            it.annotation = a.clone();
                        }
                        for (k, v) in &p.fields {
                            if v.is_empty() {
                                it.fields.remove(k);
                            } else {
                                it.fields.insert(k.clone(), v.clone());
                            }
                        }
                    }
                });
                ToolOutput::text(format!("已批次更新 {count} 個項目"))
            }
            _ => return None,
        })
    }
}
