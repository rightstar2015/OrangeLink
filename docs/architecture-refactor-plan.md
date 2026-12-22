# OrangeLink 架構盤點與重構計畫（第一階段）

- **工作分支**：`refactor/module-boundaries-20261222`
- **基準分支**：`dev_261220`
- **基準 Commit**：`73bcb263284e07954b2a294d87b82c0579315d4b`
- **遵循規範**：[AGENTS.md](../AGENTS.md)、[HANDOVER.md](../HANDOVER.md)、[SECURITY.md](../SECURITY.md)、[persistence-invariants.md](persistence-invariants.md)、[STATE_MACHINES.md](../STATE_MACHINES.md)

> [!NOTE]
> 本文件為第一階段盤點交付，不包含任何 `.rs` 程式碼修改。後續重構將依批次進行小範圍提交，不改變使用者操作、資料格式、設定格式、遷移行為與安全邊界。

---

## 一、五個目標檔案的規模與指標

| 檔案 | 總行數 | 非空行 | 正式程式碼（至 `mod tests`） | 測試程式碼 | 主要結構特徵 |
| --- | ---: | ---: | ---: | ---: | --- |
| `src/app.rs` | 3,844 | 3,618 | 2,566 行 | 1,278 行 | 31 個子模組、`App` 含 157 個欄位、`Action` 含 154 個變體 |
| `src/app/mcp_tools.rs` | 1,674 | 1,622 | 1,279 行 | 395 行 | 34 個 MCP 工具（Read 12 / Write 15 / Files 7）、`mcp_dispatch` 約 860 行 |
| `src/importer.rs` | 1,230 | 1,140 | 501 行 | 729 行 | 與 `library.rs` 雙向依賴；`import_one` 單函式約 172 行 |
| `src/config.rs` | 1,186 | 1,089 | 1,017 行 | 169 行 | `Config` 含 87 個欄位，扇出依賴 10 個模組 |
| `src/app/actions.rs` | 1,037 | 1,031 | 1,007 行 | 30 行 | 單一 `App::apply` 約 1,000 行，分派 150+ 個 `Action` 分支 |

---

## 二、現有模組依賴圖

以下依 `src/**/*.rs` 實際 `crate::` 參考整理關鍵依賴方向，標出雙向耦合與扇出中心：

```mermaid
flowchart LR
    subgraph UI["UI 層 (src/ui/*)"]
        ui_mod["ui.rs / grid / toolbar / settings / preview / smooth_scroll"]
        ui_leaf["cell / compare / fonts / inspector / pin / shortcuts / sidebar / theme"]
    end

    subgraph AppHub["App 中樞 (src/app.rs + 31 子模組)"]
        app["app.rs (157 fields, Action x154)"]
        actions["app/actions.rs (impl App)"]
        mcp_tools["app/mcp_tools.rs (impl App, 34 tools)"]
        app_subs["thumbs / lifecycle / viewer / filter / import_loop / undo / jobs / state / ..."]
    end

    subgraph Domain["領域與基礎層"]
        config["config.rs (87 fields)"]
        library["library.rs (+ organize.rs)"]
        importer["importer.rs"]
        model["model.rs"]
        media["media.rs / imaging.rs / similarity.rs"]
        ext_mods["extension / grouping / hotkey / i18n / log / nle / webclip / ytdlp / mcp"]
    end

    ui_mod --> app
    ui_mod --> config
    ui_mod --> library
    ui_leaf --> config
    ui_leaf --> model

    actions --> app
    mcp_tools --> app
    app_subs --> app

    app --> config
    app --> library
    app --> importer
    app --> media
    app --> ext_mods

    mcp_tools --> config
    mcp_tools --> library
    mcp_tools --> importer
    mcp_tools --> ext_mods

    config --> ext_mods
    config --> library
    config --> model

    library <-->|"循環依賴: dunce_abs, source_key, Known"| importer
    library --> model
    library --> media
    importer --> model
    importer --> media
```

### 關鍵結構問題

1. **`library.rs` ↔ `importer.rs` 雙向依賴**：
   - `library.rs` 呼叫 `importer::dunce_abs`、`importer::source_key` 與 `importer::Known`（行 689、1030–1031、1040、1085）。
   - `importer.rs` 依賴 `library::{item_dir, write_json, META_FILE, THUMB_FILE}`。
   - 此外 `extension.rs`、`watch.rs`、`app/mcp_tools.rs`、`app/clip_export.rs`、`app/extensions.rs`、`app/file_jobs.rs`、`app/import_loop.rs`、`app/ytdlp_ui.rs` 全部只為了 `dunce_abs` 或 `path_key` 而反向依賴 `importer.rs`。
2. **`config.rs` 責任混合與高度扇出**：
   - 同時承載 UI 枚舉與翻譯標籤、`ExportPreset`、`AutoImportRule` 比對引擎、Win32 `WindowGeom::on_screen`、87 欄位的扁平 `Config`、`reset_page`、以及含損壞保護與 v1→v4 遷移的持久化邏輯。
   - 扇出依賴 `extension`、`grouping`、`hotkey`、`i18n`、`library`、`log`、`model`、`nle`、`webclip`、`ytdlp` 共 10 個模組。
3. **`app.rs` 成為型別、純工具、協調狀態與生命週期的超級中樞**：
   - 所有 31 個 `src/app/*.rs` 子模組皆透過 `use super::*;` 與 `impl App` 存取 `App` 全部欄位。
   - 純邏輯工具（`lru_victims`、`looks_like_error`、`crop_9x16`、`sanitize_file_name`、`unique_path`、`neighbour_clip`、`clip_from_marks`）與大型狀態結構（`App`、`View`、`Action`、`Dialog`、`Confirmed`）混居同一檔。
4. **`app/mcp_tools.rs` 缺少與權限等級對應的檔案邊界**：
   - `registry()`、`access_of()`、路徑安全（`too_broad`、`resolve_import_paths`）、輸入清洗驗證與 34 個工具的 `mcp_dispatch`（約 860 行）全部集中單檔，不利於安全審查與單元測試。
5. **`app/actions.rs` 為單一巨型 `match`**：
   - 1,007 行正式程式碼只有一個 `App::apply` 函式，測試涵蓋率極低（僅 1 個測試，30 行），跨越選取、檢視器、片段、匯入、監看、設定、NLE、擴充套件等所有領域。

---

## 三、現有責任分布表

| 檔案 | 責任區塊 | 代表型別 / 函式 | 外部耦合度 | 測試狀況 |
| --- | --- | --- | --- | --- |
| `src/app.rs` | UI / 領域資料型別 | `View`, `IdsSource`, `SortKey`, `Action`, `Dialog`, `Confirmed`, `Drag*`, `ViewerTab`, `MediaTask`, `UpdateState`, `ViewKey`, `Launch` | 中（`egui`, `model`, `config`, `grouping`） | 部分（`Launch`、`ViewKey` 等） |
| `src/app.rs` | 小型檢視狀態與快取 | `JustifiedLayout`, `MultiSummary`, `ThumbCache`, `Thumb`, `Toasts`, `Toast`, `ImportLinks`, `ClipUi`, `ClipExports`, `DupSearch`, `MetaCopy`, `HoverPreview`, `Subtitles`, `Viewer` | 中（`egui::TextureHandle`, `Library`, `Item`） | 良好（字幕、多選摘要、快取上限） |
| `src/app.rs` | 純邏輯輔助函式 | `lru_victims`, `looks_like_error`, `split_by_contents`, `crop_9x16`, `sanitize_file_name`, `unique_path`, `neighbour_clip`, `clip_from_marks` | 低（幾乎無 `App` 依賴） | 良好（含 `fuzz_tests::random_file_names`） |
| `src/app.rs` | `App` 本體與協調層 | `App`（157 欄位）、`new`/`with_config`、`toast*`、`open_library`/`switch_library`/`poll_library_loading`/`library_jobs`/`stop_library_jobs`、`refresh_visible`/`compute_visible`/`refresh_smart_counts`、`select_click`/`edit_items`、`sync_mcp`/`sync_webclip`/`sync_hotkey`/`poll_update_check`/`poll_cep_install`、`eframe::App::update`、`Drop` | 極高 | 整合測試分散於 `app::tests` |
| `src/importer.rs` | Windows 路徑正規化 | `dunce_abs`, `strip_verbatim`, `source_key`, `path_key`, `is_reserved_name` | 極低（純 `std::path`/`fs`） | 良好（verbatim 邊界與保留檔名） |
| `src/importer.rs` | 去重索引與併發控制 | `Known`, `Gate`, `Pass`, `is_big_image`, `guarded` | 低（`imaging`） | 良好（`gate_tests`、大檔去重） |
| `src/importer.rs` | 匯入掃描與背景執行 | `ImportEvent`, `ImportOptions`, `ImportScan`, `collect_paths`, `scan`, `spawn` | 中（`egui::Context`, `rayon`, `walkdir`） | 良好 |
| `src/importer.rs` | 單檔匯入管線 | `import_one`（去重 → 複製 → 偵測/縮圖/色票 → 建立 `Item` → 寫入 `metadata.json` → 失敗回滾） | 高（`library`, `imaging`, `media`, `model`） | 良好（含 `library_tests`、`restore_and_similarity_tests`） |
| `src/config.rs` | 設定枚舉與預設輸出 | `ThemeSetting`, `ThemePreset`, `UiDensity`, `ViewMode`, `ImportMode`, `SettingsPage`, `ClipSort`, `PlayEngine`, `VideoEncoder`, `ExportShape`, `SubtitleStylePreset`, `ExportPreset`, `last_preset_index`, `default_export_presets` | 低（`i18n` `t!()`） | 良好 |
| `src/config.rs` | 自動分類規則引擎 | `AutoRuleMatch`, `AutoImportRule`, `preset_auto_rules` | 低（`model::Item`, `MediaKind`） | 良好 |
| `src/config.rs` | 視窗幾何與外部項目型別 | `WindowGeom`（含 Win32 `MonitorFromPoint`）、`ExtensionEntry`, `ExternalApp` | 低 | 弱 |
| `src/config.rs` | `Config` 結構與持久化 | `Config`（87 欄位）、`reset_page`、`Default`、`config_path`、`keep_broken`、`LOAD_PROBLEM`、`load`/`load_from`、`migrate`（v1→v4）、`save`/`save_to`、`remember`、`effective_volume`/`effective_hover_volume` | 中（`library::write_json_if_changed`, `log`, 10 模組型別） | 良好（R1/R1b/W2/v1-v4） |
| `src/app/mcp_tools.rs` | 路徑安全檢查 | `too_broad`, `resolve_import_paths` | 低（`importer::dunce_abs`） | 良好（A4） |
| `src/app/mcp_tools.rs` | 工具登錄表與權限等級 | `Access`, `registry()`（34 工具）, `tool_defs()`, `access_of()` | 低（`serde_json`） | 良好（`every_tool_is_listed_once_with_its_access`） |
| `src/app/mcp_tools.rs` | 參數驗證與序列化 | `str_arg`, `clean_text`, `clean_note`, `known_length`, `within_length`, `rating_arg`, `strings`, `parse_kind`, `parse_hex`, `hex`, `summary` | 低（`model::is_bidi_control`, `Library`, `Item`） | 良好（含 `fuzz_tests`） |
| `src/app/mcp_tools.rs` | 呼叫閘門與分派 | `mcp_call`（權限詢問、`ai_log`、undo seq）、`mcp_dispatch`（34 工具）、`status_json` | 高（`App`、幾乎所有功能子模組） | 良好（A3、原子批次更新、NLE、模糊測試） |
| `src/app/actions.rs` | 全域事件分派 | `App::apply(&mut self, ctx, action)`（選取/標籤/資料夾/評分/檢視器/片段/字幕/匯入/監看/設定/主題/NLE/擴充/視窗/對話框） | 極高（`App` 全體欄位與子模組） | 弱（僅 1 測試） |

---

## 四、建議的目標模組結構

採務實漸進方式：**不引入無意義的抽象層、不變更公開 API 與序列化格式、優先切斷循環依賴與安全邊界**。

```text
src/
├── path_norm.rs                  # 新增：純 Windows 路徑正規化與安全檔名（切斷 library ↔ importer 循環）
│                                 #   dunce_abs, strip_verbatim, source_key, path_key,
│                                 #   sanitize_file_name, unique_path
├── config/
│   ├── mod.rs                    # Config 結構、Default、reset_page、remember、volume helper、re-export
│   ├── types.rs                  # 設定相關 enum、ExportPreset、ExtensionEntry、ExternalApp、WindowGeom
│   ├── auto_rules.rs             # AutoRuleMatch、AutoImportRule、preset_auto_rules
│   └── storage.rs                # config_path、keep_broken、LOAD_PROBLEM、load/load_from、migrate、save/save_to
├── importer/
│   ├── mod.rs                    # ImportEvent、ImportOptions、ImportScan、collect_paths、scan、spawn、re-export path_norm
│   ├── dedupe.rs                 # Known 去重索引、is_reserved_name
│   └── pipeline.rs               # Gate/Pass、is_big_image、guarded、import_one（拆清階段與回滾）
└── app/
    ├── media_math.rs             # 純函式：crop_9x16, neighbour_clip, clip_from_marks, split_by_contents, lru_victims
    ├── toasts.rs                 # Toast, Toasts, looks_like_error（後續視需要抽出）
    ├── types.rs                  # View, IdsSource, SortKey, Action, Dialog, Confirmed, ViewerTab, MediaTask, Drag*
    ├── library_session.rs        # open_library, switch_library, poll_library_loading, library_jobs, stop_library_jobs
    ├── services.rs               # sync_mcp, sync_webclip, sync_hotkey, poll_update_check, poll_cep_install, UpdateState
    ├── mcp_tools/
    │   ├── mod.rs                # mcp_call 權限閘門、AI log、mcp_dispatch 頂層路由、status_json
    │   ├── registry.rs           # Access、registry()、tool_defs()、access_of()
    │   ├── validate.rs           # too_broad、resolve_import_paths、clean_text/clean_note、rating_arg、parse_hex、within_length、summary
    │   ├── handlers_read.rs      # 11 個 Read 工具（get_status 由 mod.rs 前置處理）
    │   ├── handlers_write.rs     # 15 個 Write 工具
    │   └── handlers_files.rs     # 7 個 Files 工具
    └── actions/
        ├── mod.rs                # App::apply 頂層路由
        ├── items.rs              # 選取、刪除/還原、資料夾、標籤、評分、自訂欄位、改名、剪貼簿
        ├── viewer_clips.rs       # 檢視器、PDF、片段標記/匯出/切片、字幕/聊天室 ASS、置頂參考圖
        ├── library_import.rs     # 匯入、重新連結、監看資料夾、智慧資料夾、標籤群組、備份、重複檢查
        └── integrations.rs       # 設定/主題、工具安裝、NLE/Premiere、擴充套件、外部程式、視窗對話框
```

> [!IMPORTANT]
> **對外相容策略**：`crate::importer::{dunce_abs, source_key, path_key}` 與 `crate::config::*`、`crate::app::*` 的既有可見性皆透過 `pub use` / `pub(crate) use` 保留，確保各子模組與外部呼叫點零破壞。

---

## 五、每個檔案的拆分計畫與小批次路線圖

每次提交只處理單一清楚的模組邊界，完成即跑相關測試與 clippy。

### Batch 1：切斷 `library` ↔ `importer` 循環依賴 ＋ 抽離 `app.rs` 純函式
- 新增 `src/path_norm.rs`：搬移 `importer.rs` 的 `dunce_abs`、`strip_verbatim`、`source_key`、`path_key`（與其測試），以及 `app.rs` 的 `sanitize_file_name`、`unique_path`（與 `fuzz_tests::random_file_names`）。
- 新增 `src/app/media_math.rs`：搬移 `app.rs` 的 `lru_victims`、`split_by_contents`、`crop_9x16`、`neighbour_clip`、`clip_from_marks` 與對應純單元測試。
- `importer.rs` 保留 `pub(crate) use crate::path_norm::dunce_abs;` 與 `pub use crate::path_norm::{path_key, source_key};`；`library.rs` 改為直接依賴 `crate::path_norm`（唯獨 `Known` 仍暫留 `importer`，待 Batch 3 視情況評估是否搬遷或保持單向）。
- **預期效益**：立即消除 8 個模組僅為路徑正規化而反向依賴 `importer.rs` 的耦合，且 `app.rs` 減少低耦合純函式雜訊。

### Batch 2：拆分 `src/config.rs` → `src/config/`
- 依責任分為 `types.rs`、`auto_rules.rs`、`storage.rs`、`mod.rs`。
- **紅線**：絕不更動任何欄位名稱、`#[serde(...)]` 屬性、`CONFIG_VERSION`（`4`）或 `migrate()` 行為；`config::tests::*` 完整保留並在原測試路徑執行。
- **注意**：`Config::load_from` 與 `save_to` 的 `unread_file` 保護、`keep_broken`、`write_json_if_changed` 完全原封不動搬移。

### Batch 3：拆分 `src/importer.rs` → `src/importer/`
- 依資料生命週期分為 `dedupe.rs`（`Known`、`is_reserved_name`）、`pipeline.rs`（`Gate`/`Pass`、`is_big_image`、`guarded`、`import_one`）、`mod.rs`（`ImportEvent`、`ImportOptions`、`ImportScan`、`collect_paths`、`scan`、`spawn`）。
- `pipeline.rs` 內將 `import_one` 的偵測/縮圖/建立 `Item` 邏輯分段為清楚的私有 helper，保留 `guarded` panic 邊界、大圖 `Gate` 與失敗回滾（刪除 `dir` + `Known::forget`）。
- 若 `library.rs` 僅剩 `Known` 依賴 `importer`，評估一併將 `Known` 置於獨立低階位置或保留 `library::known_keys` 介面，並在文件記錄最終依賴方向。

### Batch 4：拆分 `src/app/mcp_tools.rs` → `src/app/mcp_tools/`
- 對齊 `SECURITY.md` 與 `Access::{Read, Write, Files}` 權限邊界：
  - `registry.rs`：權限等級與單一真實來源 `registry()`。
  - `validate.rs`：路徑寬度防護 `too_broad`/`resolve_import_paths` 與參數清洗驗證。
  - `handlers_read.rs` / `handlers_write.rs` / `handlers_files.rs`：依權限等級隔離實作，審查時一眼可確認哪個檔案能寫庫或碰檔案系統。
  - `mod.rs`：`mcp_call` 權限閘門、AI 操作紀錄、undo seq 與 `status_json`。
- **紅線**：不可更動任何權限判斷、錯誤回傳語義、長度上限或 `registry()` 內容。

### Batch 5：拆分 `src/app/actions.rs` → `src/app/actions/`
- 將約 1,000 行的 `App::apply` 依領域分派至 `items.rs`、`viewer_clips.rs`、`library_import.rs`、`integrations.rs` 輔助方法；`mod.rs` 只負責清晰的 `match` 路由。
- 為關鍵動作補上回歸測試（如批次修改、跨檢視器跳轉、空選取邊界），避免只在執行期透過 UI 驗證。

### Batch 6：`src/app.rs` 核心瘦身
- 抽離 `types.rs`（`View`、`SortKey`、`Action`、`Dialog`、`Confirmed` 等）、`library_session.rs`（資源庫開啟/切換/背景工作停止與 `lib_epoch` 防護）、`services.rs`（`sync_mcp`/`sync_webclip`/`sync_hotkey`、`UpdateState`、`poll_update_check`、`poll_cep_install`）。
- **刻意延後項目**：將 `App` 157 個欄位拆成多個子 struct（`FilterState`、`ViewerState` 等）會連動修改 30+ 個 `src/app/*.rs` 與 `src/ui/*.rs` 檔案，風險遠高於收益；待 Batch 1–6 完成、邊界穩定後再另案評估。

---

## 六、拆分風險與測試需求

### 主要風險
1. **持久化不變式回歸**：搬移 `config.rs` 與 `importer.rs` 時若不慎改變 `cfg!(test)` 防護、`unread_file` 邏輯、`sync_all` 寫入、失敗回滾或 `keep_broken` 命名，可能危及使用者資料（`W1–W6`、`R1–R6`、`B1–B4`、`D1–D6`、`A1–A5`）。
2. **Windows 路徑安全繞過**：搬移 `dunce_abs`/`strip_verbatim`/`too_broad` 時若改變正規化順序或邊界條件，可能導致 `..`、`\\?\`、8.3 短檔名、結尾點/空白、`CON` 裝置名判斷失效。
3. **MCP 權限錯置**：拆分 `mcp_tools.rs` 時若某個工具被放進錯誤的 `handlers_*` 或遺漏 `mcp_call` 閘門／`log_ai`，將破壞權限分層與復原紀錄。
4. **i18n 掃描規則**：`t!("...")` / `tk!("...")` 必須維持同一行；搬移檔案時不得破壞 `locales/*.json` 鍵集合或 placeholder。
5. **非目標檔案誤改與排版噪音**：嚴禁整檔 `rustfmt`；Windows 下修改檔案須保留原始換行（`*.rs`/`*.toml`/`*.yml` 為 LF）。
6. **測試環境限制**：不得直接執行 `orangelink.exe`；若需手動檢查 UI 行為，一律使用 `.\scripts\dev-sandbox.ps1`。

### 各批次必跑驗證指令

1. **靜態檢查（CI 同款）**：
   ```powershell
   cargo clippy --locked --all-targets -- -D warnings
   ```
2. **持久化不變式測試（Batch 1–4 必跑）**：
   ```powershell
   cargo test --locked -- library:: importer:: config:: app::integrity:: app::tests::deleting app::tests::undoing_ app::tests::the_command_line app::tests::split_by_contents app::mcp_tools::
   ```
3. **路徑與 MCP 安全／i18n 測試**：
   - `path_norm::tests::*`（含 `..`、`\\?\`、8.3 短檔名、結尾點/空白、`CON` 裝置名）
   - `app::mcp_tools::tests::*`（含 `every_tool_is_listed_once_with_its_access`、`ai_imports_of_whole_drives_or_home_are_refused`、`other_spellings_of_home_are_too_broad`）
   - `app::mcp_tools::fuzz_tests::every_tool_survives_bad_arguments`
   - `i18n::tests::every_key_is_translated`
4. **完整測試**：
   ```powershell
   cargo test --locked
   ```
   若並行負載造成計時測試（`player::tests::ffmpeg_plays_seeks_and_pauses`、`process::tests::cancelling_ends_the_programs_a_program_started`）偶發抖動，改以 `-- --test-threads=1` 重跑確認。
5. **尚未自動化驗證項目（需於交付報告明確列出）**：
   - 實機 Windows 雙螢幕 `WindowGeom::on_screen` 還原行為。
   - 斷電情境下的 `sync_all`（見 `persistence-invariants.md` 缺口說明）。
   - 涉及實際開啟視窗／FFmpeg／Premiere CEP 的整合行為（必要時使用 `dev-sandbox.ps1` 手動抽測）。
