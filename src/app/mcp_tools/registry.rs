//! MCP tool registry and access tiers (single source of truth).

use serde_json::{json, Value};

fn ids_schema() -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": "項目 id（由 search_items 取得）" })
}

/// What a tool may touch, which decides the setting it needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    /// Searches and looks; always allowed.
    Read,
    /// Changes the library's records: needs "允許 AI 修改資源庫".
    Write,
    /// Reaches files outside the records (import, frames, clips, subtitles):
    /// needs "允許 AI 存取檔案" as well.
    Files,
}

/// Every MCP tool with what it may touch: the one list that `tools/list`, the
/// permission check and the tests all read, so they can't disagree.
pub(super) fn registry() -> Vec<(Access, Value)> {
    use Access::*;
    let kind = json!({ "type": "string", "enum": ["image", "video", "audio", "other"] });
    vec![
        (Read, json!({ "name": "get_status",
              "description": "OrangeLink 目前的狀態：資源庫（open／loading／none）、正在執行的背景工作（匯入、輸出片段、語音轉字幕、整場處理、下載…，含進度與剩餘秒數）、預覽中與選取的項目、是否允許修改。排入背景工作的工具會立即回傳，用這個查看是否完成：jobs 裡沒有該類工作就是做完了。沒有開啟資源庫時也能使用。",
              "inputSchema": { "type": "object", "properties": {} } })),
        (Read, json!({ "name": "library_info", "description": "資源庫概況：名稱、項目數、各類型數量、資料夾、標籤、智慧資料夾。",
              "inputSchema": { "type": "object", "properties": {} } })),
        (Read, json!({ "name": "search_items",
              "description": "搜尋素材。query 會比對名稱、標籤、註解、網址、副檔名與字幕文字（多個關鍵字需全部符合）。結果依加入時間新到舊。",
              "inputSchema": { "type": "object", "properties": {
                  "query": { "type": "string" },
                  "tags": { "type": "array", "items": { "type": "string" }, "description": "必須全部包含的標籤" },
                  "kind": kind,
                  "ext": { "type": "string", "description": "副檔名，例如 png、mp4" },
                  "min_rating": { "type": "integer", "minimum": 0, "maximum": 5 },
                  "color": { "type": "string", "description": "主要顏色，#RRGGBB" },
                  "folder_id": { "type": "string" },
                  "smart_folder_id": { "type": "string" },
                  "untagged": { "type": "boolean", "description": "只找沒有標籤的項目" },
                  "include_trash": { "type": "boolean" },
                  "limit": { "type": "integer", "minimum": 1, "maximum": 200, "default": 50 },
                  "offset": { "type": "integer", "minimum": 0, "default": 0 } } } })),
        (Read, json!({ "name": "get_item", "description": "單一項目的完整資訊（含檔案路徑、色票、字幕/文字內容）。",
              "inputSchema": { "type": "object", "properties": { "id": { "type": "string" } }, "required": ["id"] } })),
        (Read, json!({ "name": "get_thumbnail", "description": "取得項目的縮圖（圖片），用來查看內容、判斷該加什麼標籤。",
              "inputSchema": { "type": "object", "properties": { "id": { "type": "string" } }, "required": ["id"] } })),
        (Read, json!({ "name": "list_folders", "description": "資料夾樹（id、名稱、項目數）。",
              "inputSchema": { "type": "object", "properties": {} } })),
        (Read, json!({ "name": "list_tags", "description": "所有標籤與使用次數、標籤群組。",
              "inputSchema": { "type": "object", "properties": {} } })),
        (Read, json!({ "name": "select_items", "description": "在 OrangeLink 視窗中選取並顯示這些項目，讓使用者看到找到的素材。",
              "inputSchema": { "type": "object", "properties": { "ids": ids_schema() }, "required": ["ids"] } })),
        (Write, json!({ "name": "add_tags", "description": "為項目加上標籤。",
              "inputSchema": { "type": "object", "properties": { "ids": ids_schema(),
                  "tags": { "type": "array", "items": { "type": "string" } } }, "required": ["ids", "tags"] } })),
        (Write, json!({ "name": "remove_tags", "description": "從項目移除標籤。",
              "inputSchema": { "type": "object", "properties": { "ids": ids_schema(),
                  "tags": { "type": "array", "items": { "type": "string" } } }, "required": ["ids", "tags"] } })),
        (Write, json!({ "name": "set_rating", "description": "設定評分（0 = 清除）。",
              "inputSchema": { "type": "object", "properties": { "ids": ids_schema(),
                  "rating": { "type": "integer", "minimum": 0, "maximum": 5 } }, "required": ["ids", "rating"] } })),
        (Write, json!({ "name": "set_annotation", "description": "設定或附加項目的註解。",
              "inputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "text": { "type": "string" },
                  "append": { "type": "boolean", "default": false } }, "required": ["id", "text"] } })),
        (Write, json!({ "name": "rename_item", "description": "修改項目的顯示名稱（不改硬碟上的檔名）。",
              "inputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "name": { "type": "string" } },
                  "required": ["id", "name"] } })),
        (Write, json!({ "name": "create_folder", "description": "建立資料夾，回傳新資料夾 id。",
              "inputSchema": { "type": "object", "properties": { "name": { "type": "string" },
                  "parent_id": { "type": "string" } }, "required": ["name"] } })),
        (Write, json!({ "name": "rename_folder", "description": "重新命名資料夾。",
              "inputSchema": { "type": "object", "properties": { "folder_id": { "type": "string" }, "name": { "type": "string" } },
                  "required": ["folder_id", "name"] } })),
        (Write, json!({ "name": "delete_empty_folder", "description": "刪除空的資料夾（裡面沒有項目也沒有子資料夾才會刪除；不影響任何素材）。",
              "inputSchema": { "type": "object", "properties": { "folder_id": { "type": "string" } }, "required": ["folder_id"] } })),
        (Write, json!({ "name": "add_to_folder", "description": "把項目加入資料夾（項目可同時在多個資料夾）。",
              "inputSchema": { "type": "object", "properties": { "ids": ids_schema(), "folder_id": { "type": "string" } },
                  "required": ["ids", "folder_id"] } })),
        (Write, json!({ "name": "remove_from_folder", "description": "把項目移出資料夾（不會刪除檔案）。",
              "inputSchema": { "type": "object", "properties": { "ids": ids_schema(), "folder_id": { "type": "string" } },
                  "required": ["ids", "folder_id"] } })),
        (Write, json!({ "name": "create_smart_folder", "description": "以條件建立智慧資料夾。",
              "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "query": { "type": "string" },
                  "tags": { "type": "array", "items": { "type": "string" } }, "kind": kind,
                  "min_rating": { "type": "integer" }, "parent_id": { "type": "string", "description": "智慧資料夾群組 id" } },
                  "required": ["name"] } })),
        (Files, json!({ "name": "import_files", "description": "匯入檔案或資料夾（背景執行，立即回傳；同時只能有一個匯入，用 get_status 查看是否完成）。link=true 時保留在原位置不複製。",
              "inputSchema": { "type": "object", "properties": {
                  "paths": { "type": "array", "items": { "type": "string" } },
                  "link": { "type": "boolean", "default": true } }, "required": ["paths"] } })),
        (Read, json!({ "name": "get_subtitles",
              "description": "影片/音訊的字幕（自動找同名 .srt/.vtt），每句含開始與結束秒數。可用來找出某句台詞出現的時間，再用 add_clip 標記片段。",
              "inputSchema": { "type": "object", "properties": { "id": { "type": "string" },
                  "query": { "type": "string", "description": "只回傳包含這段文字的句子" } }, "required": ["id"] } })),
        (Write, json!({ "name": "add_clip", "description": "在影片/音訊上標記一個片段（入點到出點，單位秒），回傳片段 id。匯出 Premiere XML 時會一起輸出。",
              "inputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "start": { "type": "number" },
                  "end": { "type": "number" }, "name": { "type": "string" } }, "required": ["id", "start", "end"] } })),
        (Files, json!({ "name": "capture_frame", "description": "把影片某個時間點（秒）的畫面存成圖片並匯入資源庫（背景執行，立即回傳；用 get_status 查看是否完成）。",
              "inputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "time": { "type": "number" } },
                  "required": ["id", "time"] } })),
        (Write, json!({ "name": "delete_clip", "description": "刪除項目上的片段。",
              "inputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "clip_id": { "type": "string" } },
                  "required": ["id", "clip_id"] } })),
        (Read, json!({ "name": "list_smart_folders",
              "description": "智慧資料夾樹：id、名稱、是否為群組、上層群組、目前符合的項目數與條件。用 search_items 的 smart_folder_id 取得裡面的項目。",
              "inputSchema": { "type": "object", "properties": {} } })),
        (Read, json!({ "name": "get_signals",
              "description": "直播影片的精華訊號：聊天室熱度（需要同名 .live_chat.json）與音量（需先分析，find_highlight_candidates 會做）。回傳最突出的時間點（秒）、分數、原因，以及每 30 秒一格的聊天量與最大音量，讓你自己判斷精華並用 add_clip 標記、命名。",
              "inputSchema": { "type": "object", "properties": { "id": { "type": "string" },
                  "top": { "type": "integer", "minimum": 1, "maximum": 100, "default": 20, "description": "回傳幾個高峰" } }, "required": ["id"] } })),
        (Files, json!({ "name": "find_highlight_candidates",
              "description": "排入背景的整場處理：分析音量（已分析過會沿用）、在聊天和音量高峰建立「候選 01」等片段（取代還沒改名的舊候選），沒有字幕時排入語音轉字幕。耗時工作，立即回傳；用 get_status 查看進度，完成後用 get_item 看 clips（note 是被選上的原因）。",
              "inputSchema": { "type": "object", "properties": { "ids": ids_schema() }, "required": ["ids"] } })),
        (Files, json!({ "name": "export_clip",
              "description": "用輸出預設組把片段寫成檔案（加入背景輸出佇列，立即回傳）。preset 是預設組名稱（部分即可），省略時用第一個；vertical=true 時用第一個直式 9:16 預設組。預設組可能會燒入字幕、標準化響度，並在完成後匯入資源庫。用 get_status 查看輸出佇列。",
              "inputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "clip_id": { "type": "string" },
                  "preset": { "type": "string" }, "vertical": { "type": "boolean", "default": false } }, "required": ["id", "clip_id"] } })),
        (Files, json!({ "name": "generate_subtitles",
              "description": "把影片／音訊排入 Whisper 語音轉字幕（背景執行，立即回傳）。需要使用者已下載 Whisper 模型。用 get_status 查看進度，完成後可用 get_subtitles 讀取。",
              "inputSchema": { "type": "object", "properties": { "ids": ids_schema() }, "required": ["ids"] } })),
        (Write, json!({ "name": "set_fields",
              "description": "設定自訂欄位（例如 授權、拍攝地點、客戶）。fields 是「欄位名稱 → 值」，值為空字串表示清除。新欄位名稱會自動加入資源庫。",
              "inputSchema": { "type": "object", "properties": { "ids": ids_schema(),
                  "fields": { "type": "object", "additionalProperties": { "type": "string" } } }, "required": ["ids", "fields"] } })),
        (Write, json!({ "name": "batch_update_items",
              "description": "一次更新多個項目各自的標籤、評分、註解、名稱與自訂欄位（單次復原步驟；任一筆驗證失敗則全部不套用）。",
              "inputSchema": { "type": "object", "properties": {
                  "updates": { "type": "array", "maxItems": 200, "items": { "type": "object", "properties": {
                      "id": { "type": "string" },
                      "name": { "type": "string" },
                      "rating": { "type": "integer", "minimum": 0, "maximum": 5 },
                      "add_tags": { "type": "array", "items": { "type": "string" } },
                      "remove_tags": { "type": "array", "items": { "type": "string" } },
                      "annotation": { "type": "string" },
                      "fields": { "type": "object", "additionalProperties": { "type": "string" } }
                  }, "required": ["id"] } }
              }, "required": ["updates"] } })),
        (Read, json!({ "name": "list_extensions",
              "description": "列出已信任且啟用的外部擴充套件與其可用動作（extension_id、action_id、回傳類型與適用媒體）。",
              "inputSchema": { "type": "object", "properties": {} } })),
        (Files, json!({ "name": "run_extension",
              "description": "對指定項目排入已信任的外部擴充套件動作（背景執行，立即回傳；用 get_status 查看進度）。",
              "inputSchema": { "type": "object", "properties": {
                  "extension_id": { "type": "string" },
                  "action_id": { "type": "string" },
                  "ids": ids_schema()
              }, "required": ["extension_id", "action_id", "ids"] } })),
        (Files, json!({ "name": "send_to_nle",
              "description": "透過 NLE 兼容層將選取的媒體項目或指定片段傳送到剪輯軟體（premiere、resolve、after_effects、capcut、fcp7_xml）。至少提供 ids 或 clips 其中之一。",
              "inputSchema": { "type": "object", "properties": {
                  "target": { "type": "string", "enum": ["premiere", "resolve", "after_effects", "capcut", "fcp7_xml"], "description": "省略時使用設定中的目標剪輯軟體" },
                  "mode": { "type": "string", "enum": ["playhead", "append", "bin"], "description": "時間軸放置方式，省略時依目前設定" },
                  "sequence_name": { "type": "string", "description": "序列或剪映草稿名稱，省略時使用資源庫名稱" },
                  "ids": ids_schema(),
                  "clips": { "type": "array", "maxItems": 200, "items": { "type": "object", "properties": {
                      "id": { "type": "string" },
                      "clip_id": { "type": "string" }
                  }, "required": ["id", "clip_id"] }, "description": "依序傳送的特定片段清單" }
              } } })),
    ]
}

/// Tool list for `tools/list`, each marked read-only or not for the client.
pub fn tool_defs() -> Value {
    registry()
        .into_iter()
        .map(|(access, mut def)| {
            def["annotations"] = json!({ "readOnlyHint": access == Access::Read });
            def
        })
        .collect()
}

/// What `name` may touch; None for a tool that doesn't exist.
pub(super) fn access_of(name: &str) -> Option<Access> {
    registry().into_iter().find(|(_, d)| d["name"] == name).map(|(a, _)| a)
}
