# 🍊 OrangeLink

**繁體中文** · [简体中文](docs/README.zh-CN.md) · [English](docs/README.en.md) · [日本語](docs/README.ja.md) · [한국어](docs/README.ko.md)

> **專為創作者、剪輯師與實況精華製作打造的本機素材管理 × 剪輯工作流工具**
>
> 單一 Windows 執行檔（Rust + [egui](https://github.com/emilk/egui)），免安裝、無資料庫、無雲端綁定，結合 **NLE 剪輯軟體兼容層**、**字體與系統已安裝字體檢視**、**安全監看資料夾**、**直播精華工作台**、**多重視覺主題** 與 **MCP AI 協作**。

*OrangeLink is a fast, local-first Windows desktop asset manager and video-editing companion built with Rust and [egui](https://github.com/emilk/egui). Organize images, videos, audio, fonts (including system installed fonts), subtitles, and PDFs in a plain-file library, mark highlights, and send clips straight to Premiere Pro, DaVinci Resolve, After Effects, or other NLEs through an extensible NLE bridge.*

![OrangeLink 主視窗：左側是類型與智慧資料夾，中間是縮圖格狀檢視（縮圖右下角顯示評分），右側是選取素材的評分與標籤](docs/images/hero.png)

---

## ✨ 為什麼選擇 OrangeLink？

| 特色 | 說明 |
| --- | --- |
| **極速本機、單檔免安裝** | 單一 `OrangeLink.exe`，零資料庫、純檔案結構，所有資料都在你掌控的資料夾裡，隨時備份或遷移。 |
| **NLE 剪輯軟體兼容層** | 內建統一的 `NleAdapter` 橋接架構：支援 **Premiere Pro**（一鍵安裝 CEP 面板並啟用 `PlayerDebugMode` + Subclip 順序送軌）、**DaVinci Resolve**（FCP7 XML + Python 自動匯入）、**After Effects**（ExtendScript `.jsx`）、**CapCut / 剪映**（原生 `draft_content.json` 草稿資料夾含同步字幕軌）與通用 XML，亦支援 MCP `send_to_nle` 與多片段批次送軌。 |
| **字體 & 已安裝字體雙檢視** | 獨立「**字體**」與「**已安裝字體**」分類：背景非同步算圖（LIFO 可見優先 + LRU 紋理快取）、完整 SFNT／`.ttc` 中英家族名與 PostScript 名解析、自訂預覽文字／字級、**★ 收藏** 與最多 6 款 **⚖ 並排試字**。 |
| **音效雙色波形 & 區間拖曳出軌** | 工具列獨立靜音／音量防爆耳；無封面音訊自動繪製雙色 Peak/RMS 波形卡（含 dBFS 與 BPM 節拍徽章）；預覽波形可直接拖曳框選 `[I..O]` 區間，一鍵 **🎧 剪出區間**（複製檔案至剪貼簿 `Ctrl+V`）或 **📦 拖曳區間** 原生 OLE 拖入剪輯軟體。 |
| **安全監看資料夾 & 自動分類規則** | 監看資料夾內建 49+ 種危險副檔名黑名單、系統目錄防護與創作者媒體白名單模式；支援 7 種條件的 **自動分類與標籤規則**（Shorts／音效／BGM／LUT 一鍵預設規則）。 |
| **直播精華、多音軌與 ASS 視覺疊加** | 支援 **OBS 多音軌偵測與切換**（同步連動播放、Whisper 轉錄與音量分析）、**4 款 ASS 動態樣式字幕模板**（經典白字／半透明黑底膠囊／綜藝亮黃粗邊／清爽青白字）與 **直播聊天室彈幕 ASS 視覺疊加** 燒錄／匯出。 |
| **全格式預覽 & 置頂參考小窗** | 支援 **動態 GIF / WebP / APNG** 多影格播放、**`.cube` 3D LUT** Before/After 調色對照卡、SVG 尺寸解析，以及 **📌 置頂參考小窗**（最多 8 張浮動置頂、滾輪縮放、拖曳平移與亮度調整）。 |
| **5 套視覺主題 × 極簡看圖** | 經典橘色、柔和無印風、靜謐抹茶、專業暗房、晨霧藍（皆支援深／淺色＋自訂強調色），一鍵切換極簡無干擾看圖模式。 |
| **多語系 & AI 協作** | 繁體中文、简体中文、English、日本語、한국어 五語切換；內建本機 MCP Server 與瀏覽器擷取擴充。 |

---

## 🚀 核心功能一覽

### 1. 素材庫管理、極簡看圖與進階篩選

- **多媒體一站整合**：圖片、影片、音訊、字體、PDF 與一般檔案集中管理，支援建立多個獨立資源庫。
- **彈性匯入模式**：可選「複製到資源庫」或「保留在原位置（🔗 連結）」；一次拖入大量檔案時先顯示總數、大小與重複檢查，確認後再匯入。
- **細緻篩選與搜尋**：支援名稱、標籤、註解、網址、自訂欄位與字幕台詞全文搜尋（如 `ext:png rating:4`、`貓 OR 狗`、`-草稿`、`dur>10m`、`w>=1920`），篩選面板另支援 **方向（橫式／直式／方形）**、**自訂欄位**、**評分** 與 **主色調**。
- **高效率操作**：`Ctrl + K` 指令面板快速跳轉或批次歸檔、圖片並排比較（2–4 張）、圖片檢視旋轉／水平翻轉／透明棋盤格背景、進階批次重新命名（`{date}`、`{w}x{h}`、`{ext}` 與尋找取代）、批次圖片轉檔縮放（WebP / JPG / PNG）與清冊匯出（CSV / JSON）。

![匯入前確認：顯示 30 個檔案共 32.1 MB，可選擇存放方式、資料夾與標籤](docs/images/import-dialog.png)

![圖片檢視器：右側的資訊面板可以直接評分、加標籤、放進資料夾，也列出主要色彩與檔案資訊](docs/images/viewer-info.png)

![按 Ctrl + K 輸入「燈」，找到標籤「燈籠」；Enter 就切到該標籤，也能把選取的素材直接加上這個標籤](docs/images/command-palette.png)

![搜尋 ext:png rating:4 後，只剩下四星以上的 PNG 圖片](docs/images/search.gif)

### 2. 剪輯軟體橋接（NLE 兼容層）

- **統一兼容層設計**：透過模組化 `NleAdapter` 介面，將選取素材或已標記的精華片段直接送往目標剪輯軟體，方便未來持續擴充更多剪輯工具。
- **Premiere Pro 深度支援**：在「設定 → 整合」中可一鍵產生 **Premiere Pro CEP 擴充面板（`com.orangelink.nlebridge`）**，支援將素材與子片段（含入點／出點）直接插入播放頭或附加到時間軸結尾；同時保留 FCP7 XML 匯出與 OS 檔案拖曳入軌。
- **跨軟體互通**：內建 **DaVinci Resolve**（FCP7 XML 精確 NTSC `1000/1001` 幀率與 9:16 裁切 + Python 自動匯入腳本）、**After Effects**（ExtendScript `.jsx`）、**CapCut / 剪映**（原生 `draft_content.json` 草稿資料夾含同步字幕軌）與 **通用 XML** 轉接器；支援多選片段批次送軌與 MCP `send_to_nle` 工具。

### 3. 字體檢視 & 系統已安裝字體

- **字體（資源庫）**：獨立篩選資源庫內所有 `.ttf`、`.otf`、`.ttc`、`.woff`、`.woff2`、`.fon` 字體檔，免安裝即自動繪製字體預覽縮圖與樣本頁。
- **已安裝字體（系統）**：直接掃描 Windows 系統與使用者已安裝字體，提供搜尋、**自訂預覽文字**、**即時字級調整**、一鍵複製字體名稱、開啟字體檔案位置與連結匯入資源庫。

### 4. 安全監看資料夾（Watch Folders）

- 透過作業系統檔案事件（搭配定時掃描備援），當錄影檔、下載檔或輸出素材寫入完成後自動匯入並套用指定資料夾與標籤。
- **內建安全檢查**：
  - 禁止監看整個磁碟根目錄、Windows 系統資料夾（`Windows`、`Program Files`、`ProgramData`）、整個使用者家目錄、AppData 根目錄與 OrangeLink 資源庫本身（防止遞迴無限匯入）。
  - 自動攔截 `.exe`、`.bat`、`.ps1`、`.msi`、`.lnk`、`.vbs`、`.iso` 等高風險可執行檔與腳本，並防止符號連結／路徑遍歷逃逸。

### 5. 影片預覽、主畫面音效控管與直播精華工作台

- **主畫面快速音量／靜音控制**：工具列直接提供靜音按鈕與預覽音量滑桿，與懸停預覽及播放器即時同步，檢視大量音效庫時不再擔心突然爆音。
- **硬體解碼與字幕校對**：優先使用 Windows Media Foundation GPU 硬體解碼，自動載入同名 `.srt`／`.vtt` 或以 Whisper 在本機轉錄，支援搜尋台詞、尋找取代、時間軸整體位移與復原。
- **精華候選與直式短片**：讀取 `.live_chat.json` 聊天室熱度與音量曲線自動標出高峰候選；按 `I`／`O` 標記入出點、`V` 切換 9:16 裁切框並即時預覽字幕燒錄效果，支援單片輸出與**多片段合併跳剪輸出**。

![剪輯工作台：右側是片段列表，虛線框是自動找出的精華候選（可保留或刪除）；時間軸上方是聊天室熱度，下方標出片段的位置](docs/images/preview-clips.png)

![在影片上按 I 設入點、O 設出點，再按 Enter 加入片段](docs/images/clips.gif)

![字幕分頁的校對工具：可以尋找並取代、整體位移時間，也能逐句修改](docs/images/subtitle-proofread.png)

### 6. 相似重複清理與資料安全

- **完全相同與視覺相似偵測**：逐位元組確認重複檔案，或以感知雜湊找出相似縮圖；支援分組保留、合併標籤註解與可復原刪除。
- **自動存檔與每日備份**：每 2 秒自動存檔、每日自動備份並支援一鍵還原；永久刪除「保留在原位置」項目時，預設不會刪除硬碟原始檔。

![可能重複的素材：兩張內容相近的圖片被分在同一組](docs/images/duplicates.png)

![資源庫選單：開啟其他資源庫、監看資料夾、檢查與重新連結遺失的檔案、找出重複、檢查資源庫、從備份還原等](docs/images/library-menu.png)

更多細節功能見 [docs/FEATURES.md](docs/FEATURES.md)。

---

## 📦 下載與安裝

**系統需求：Windows 10 或 11（64 位元）。**

1. 到 [GitHub Releases](https://github.com/rightstar2015/OrangeLink/releases) 下載最新版的 `OrangeLink-v版本-windows-x64.zip`。
2. 解壓縮到任意資料夾，直接執行 `OrangeLink.exe`。
3. 可使用同一個 Release 隨附的 `SHA256SUMS.txt` 驗證下載完整性：`sha256sum -c SHA256SUMS.txt`。

下列外部工具**不包含**在 zip 中，可視需求於程式內一鍵安裝：

| 工具 | 用途 |
| --- | --- |
| [FFmpeg](https://ffmpeg.org/) | 影片縮圖、播放備援、片段裁切與合併輸出、語音轉字幕（需含 whisper 的 FFmpeg 8+） |
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | 從網址下載影片、音訊與直播聊天室 |

## 🧭 快速上手

1. 開啟 OrangeLink，按「＋ 新建資源庫…」選擇一個資料夾。
2. 將圖片、影片、音效、字體或整個資料夾拖進視窗。
3. 在左側「類型」瀏覽 **字體** 或 **已安裝字體**，或在資源庫選單設定 **監看資料夾**。
4. 使用右上角工具列快速調整 **預覽音量／靜音**、切換 **極簡看圖模式**，或在「設定 → 一般」切換 5 套視覺主題。
5. 右鍵素材或雙擊影片標記片段後，直接「🎬 傳送到 Premiere Pro」（或其他 NLE）。
6. 按 `?` 或 `F1` 隨時查看完整快速鍵表。

## 快速鍵

按 `?` 或 F1 可以在程式裡開啟這張表。

一般：

| 按鍵 | 動作 |
| --- | --- |
| ? / F1 | 快速鍵一覽 |
| Ctrl + F | 搜尋 |
| Ctrl + K | 前往資料夾、智慧資料夾、標籤或執行指令（有選取時也能直接加入資料夾或標籤） |
| Alt + ← / Alt + → | 上一個 / 下一個檢視（資料夾、標籤、搜尋、相似結果…，含捲動位置與選取；滑鼠側鍵也可以） |
| Ctrl + Z / Ctrl + Y | 復原 / 重做（標籤、評分、名稱、資料夾、智慧資料夾、標籤群組、欄位等修改，含 AI 的修改） |
| Ctrl + C | 複製選取的檔案（可貼到檔案總管、Premiere） |
| Ctrl + V | 匯入剪貼簿裡的檔案或截圖 |
| Ctrl + Alt + Shift + O | 在任何程式裡叫出 OrangeLink 並聚焦搜尋框（可在設定修改） |

格狀檢視：

| 按鍵 | 動作 |
| --- | --- |
| 點兩下 / Enter / 空白鍵 | 預覽 |
| 方向鍵 | 移動選取 |
| Ctrl / Shift + 點擊 | 多選 / 範圍選取 |
| 在空白處拖曳 | 框選（按住 Ctrl / Shift 可加選；清單檢視可從名稱以外的欄位開始拖曳） |
| Ctrl + A | 全選 |
| 0～5 | 為選取的項目評分（0 = 清除） |
| F2 | 重新命名：單選時直接在名稱位置編輯（Enter 確認、Esc 取消），多選時開啟批次重新命名 |
| Delete | 移到垃圾桶（在垃圾桶中為永久刪除） |
| Ctrl + 滾輪 | 調整縮圖大小（格狀、比例檢視） |
| 拖曳縮圖到資料夾 / 標籤 | 分類 |
| Esc | 取消選取 |

預覽圖片與 PDF：

| 按鍵 | 動作 |
| --- | --- |
| ← / → / ↑ / ↓ | 上一張 / 下一張（PDF 為換頁，翻過最後一頁換到下一個素材） |
| PageUp / PageDown | PDF 換頁 |
| Ctrl + ← / → | 上一個 / 下一個素材 |
| 滾輪 | 縮放（PDF 為換頁，Ctrl + 滾輪縮放） |
| 點兩下 | 在符合視窗與 100% 之間切換 |
| 0～5 | 為目前的素材評分 |
| Esc / Enter / 空白鍵 | 關閉預覽 |

預覽影片與音訊：

| 按鍵 | 動作 |
| --- | --- |
| 空白鍵 / K | 播放或暫停 / 暫停並回到正常速度 |
| L | 播放；播放中再按加速到 2×、4×（Media Foundation） |
| ← / → | 倒退 / 前進 5 秒 |
| Shift + ← / → | 倒退 / 前進 1 秒 |
| , / . | 上一格 / 下一格（會先暫停） |
| J | 倒播，再按加快（Media Foundation；FFmpeg 播放引擎是倒退 5 秒） |
| Home / End | 跳到開頭 / 結尾 |
| I / O | 設定片段入點 / 出點 |
| Enter | 有入點或出點時加入片段 |
| V | 切換 9:16 裁切框（橫式影片） |
| Ctrl + ← / →、PageUp / PageDown | 上一個 / 下一個素材 |
| ↑ / ↓、[ / ] | 上一個 / 下一個片段（選取並播放） |
| Y / N | 保留 / 刪除選取的片段，再跳到下一個（可復原） |
| Delete | 片段分頁有選取片段時，刪除這些片段（可復原） |
| 0～5 | 為目前的素材評分 |
| Esc | 關閉預覽 |

跳轉時畫面中央會短暫顯示「+5s」之類的提示。拖曳時間軸時，Media Foundation 會一路顯示經過的畫面（播放中會先暫停，放開後從該處繼續）；FFmpeg 則在放開後才跳轉。暫停時跳轉或逐格也會顯示該位置的畫面。片段列表的 ▶ 播到出點會停止，勾選「循環播放片段」則會從入點重播。

## 進階功能

- **AI 整理（MCP）**：在設定中啟用本機 MCP 伺服器後，Claude 等 AI 助理可以搜尋素材、看縮圖、加標籤、評分、整理資料夾。預設只能查看；修改資料庫要另外授權，每次修改都可以復原，AI 不會刪除素材或任何檔案。只接受本機連線，需要 token。設定步驟、工具列表與權限說明見 [docs/FEATURES.md](docs/FEATURES.md#ai-整理mcp)，安全性設計見 [SECURITY.md](SECURITY.md)。
- **瀏覽器擴充功能（Brave / Chrome / Edge）**：在網頁的圖片、影片或檔案連結上按右鍵「加入 OrangeLink」，直接進入資源庫並記錄來源頁面。只接受本機連線與正確的配對碼；可執行檔等危險格式會被拒收。安裝步驟與權限說明見 [docs/FEATURES.md](docs/FEATURES.md#瀏覽器擴充功能brave--chrome--edge)，安全性見 [SECURITY.md](SECURITY.md)。
- **擴充套件**：把你自己電腦上的一個資料夾加入並信任後，OrangeLink 可以把影片或音訊交給它，請它找精華片段，結果會變成剪輯工作台裡的精華候選，照平常方式審核。擴充用資料夾裡的一份 JSON 清單描述，只在本機執行，不能直接修改資源庫，整批結果可以復原。信任擴充就是信任它的程式碼，請只加入你自己寫的或信任的擴充。格式與寫法見 [docs/EXTENSIONS.md](docs/EXTENSIONS.md)。
- **從網址下載**：「＋ 匯入」→「從網址下載」，透過你安裝的 yt-dlp 下載 mp4、mp3、m4a 或直播聊天室並自動匯入。請只下載你有權使用的內容，並遵守各網站的使用條款與著作權法規。細節見 [docs/FEATURES.md](docs/FEATURES.md#從網址下載yt-dlp)。

## 從原始碼建置

需要 Rust（版本固定在 `rust-toolchain.toml`，rustup 會自動安裝那一版）：

```powershell
cargo build --release --locked
```

執行檔在 `target\release\orangelink.exe`。開發時請用 `.\scripts\dev-sandbox.ps1` 執行，它會把設定和資源庫放在 `_test_sandbox\` 而不是你真實的 `%APPDATA%`。測試、commit 規則和參與開發的方式見 [CONTRIBUTING.md](CONTRIBUTING.md)。發布是維護者的工作，見 [docs/RELEASING.md](docs/RELEASING.md)。

## 授權、致謝與免責聲明

OrangeLink 以 [MIT 授權](LICENSE) 釋出。部分檔案改寫自 [Prime Files](https://github.com/CakeDev4k/prime-files)（MIT）；介面配色以 [Catppuccin](https://github.com/catppuccin/egui)（MIT）為基礎。編譯進執行檔的套件與字型，以及不隨附的外部程式（FFmpeg、yt-dlp、Whisper 模型等），都列在 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

OrangeLink 是獨立專案，與任何商業素材管理軟體沒有隸屬或相容關係。Adobe 與 Premiere Pro 是 Adobe 的商標，本專案與 Adobe 沒有隸屬關係；匯出的 XML 是一般的交換格式，不保證每個 Premiere Pro 版本都能完整讀取。本軟體依 MIT 授權「按現狀」提供，不附任何擔保；請自行備份重要的素材與資源庫。

## 回報問題

- 一般問題與建議：到 [GitHub Issues](https://github.com/rightstar2015/OrangeLink/issues) 開一個 issue（需要 GitHub 帳號）。程式裡的「❓ 說明」→「回報問題」也會開啟同一個頁面。
- 回報時可以從「…」選單複製最後 200 行記錄貼上；記錄裡的使用者資料夾會寫成 `~`，token 和配對碼會隱藏，也不會自動上傳。
- **安全性問題請不要開公開的 issue**，回報方式見 [SECURITY.md](SECURITY.md)。
