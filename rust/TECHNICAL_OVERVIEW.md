# ROItemSearchApp Rust：重構技術與維護說明

本文件供原專案維護者及後續貢獻者了解重構後的設計、使用者操作差異、擴充方式與驗證依據。原工具奠定了角色配裝、效果、傷害及查詢工具的功能基礎；本次重構保留這些成果，將程式從 Python 桌面程式逐步移植成獨立 Rust Core 與 Tauri 桌面介面。

**目標不是重製遊戲伺服器，也不是逐行翻譯 Python。** 遊戲實際公式及客戶端資料可能不完整；原版結果是重要的回歸依據，但已確認的原版錯誤不應成為新版規則。

## 1. 重構重點

| 原版維護情境 | Rust 版設計 |
| --- | --- |
| 中文名稱可能同時用於顯示、查詢及計算 | 官方數字 ID 為身分，自訂物件採獨立穩定 ID；顯示名稱及舊檔名稱轉譯在 IO/UI |
| UI 事件、裝備效果和傷害公式相互依賴 | Core 為獨立程式庫；桌面以型別化 IPC 使用 Core，未來 Web/API 亦可共用 |
| 部分規則、物品清單及特殊效果靠手動補充 | 以官方可取得資料建立 Catalog；官方未提供的規則使用可追溯的版本化 JSON，必要時保留自訂 Lua 效果 |
| 裝備切換、技能條件及例外可能受舊狀態影響 | 資料快照唯讀，每次計算建立獨立 Context；預設值、指定值與實際生效值分開 |
| 不同工具可能各自讀資料或推導結果 | 共用來源快照、ID、效果管線、角色與傷害 facade |
| 結果主要由格式化文字呈現及比較 | 結構化數值、乘區與診斷；精確整數差分及獨立百分比，UI 只負責呈現 |
| 難以判斷重構是否改變部分公式 | 固定 Python oracle、真實匿名計算樣本、差分、邊界回歸及 fuzz；不得以個案分支湊測試 |

## 2. 程式結構及資料流

```text
rust/
├── src/core/
│   ├── calculation/          角色狀態、傷害、減傷、技能公式、詠唱、比較、連段
│   ├── entities/             裝備、角色、職業、技能、怪物等領域型別與合法性
│   ├── effects/              效果語義、條件／opcode、套裝與增益、執行與聚合
│   ├── loadout/              Catalog、配裝計畫、角色狀態及執行
│   ├── io/                   官方資料、版本、檔案格式、舊檔轉譯、計算配接
│   │   ├── adapters/         計算 facade、舊檔轉譯、RRF 專案轉換等
│   │   ├── runtime_catalog/  loading、assembly、queries、skill_tree
│   │   └── rrf/              RRF 封包、欄位與原始觀測解碼
│   └── tools/                附魔、改造、符文、查詢、Replay 統計及歸因
├── data/                     版本化規則、來源清單、自訂腳本、必要二進位表
├── tests/ / fixtures/        測試及可追溯的固定資料
└── desktop/
    ├── host-core/            應用程式服務、編輯工作階段、持久化與工具投影
    ├── src-tauri/            平台視窗、檔案對話框、安全 IPC、DP 網路及憑證
    └── ui/                   HTML、CSS、JavaScript；不另寫遊戲公式
        ├── state/            編輯與顯示狀態
        ├── adapters/         IPC 呼叫
        ├── controllers/      互動與工作流程
        ├── views/            顯示及工具 UI
        └── presentation/     共用 CSS、主題與在地化
```

```text
官方資料 / 自訂規則 / 舊 JSON、PNG、RRF
            ↓ IO 解碼、來源確認、正規化
  RuntimeCatalog + NativeProject (V3)
            ↓ 獨立的請求與已驗證資料
  CalculationCatalog + Calculation Context
            ↓
  裝備、附魔、套裝、技能、Buff/Trigger → 聚合角色狀態
            ↓
  各 Skill ID 的傷害、減傷、詠唱、冷卻、ASPD 與診斷
            ↓ 結構化輸出
  Desktop Host / 未來 CLI、HTTP Adapter
            ↓
  Tauri WebView、工具視窗、ROC 匯出
```

Lua 語法解析屬於 IO；實際效果語義與執行屬於 effects/Core。RRF 解碼也在 IO，而重播統計、HP、狀態和來源歸因是觀測分析，並非用傷害公式反推觀測。裝備與技能查詢可在不執行完整傷害計算的情況下使用同一份 Catalog。

更詳細的依賴與資料載入契約請見 [ARCHITECTURE.md](ARCHITECTURE.md)。

## 3. 如何呼叫計算核心

`ro-core` 不需要 Tauri、WebView2 或 Python runtime。Host 依固定來源建立 `RuntimeCatalog`，解析專案後可呼叫：

| 接口 | 用途 |
| --- | --- |
| `RuntimeCatalog::calculate_project` | V3 專案的角色、效果、攻擊與防禦計算 |
| `RuntimeCatalog::calculate_project_with_skills` | 相同角色狀態下，多個獨立 Skill ID／等級的正式計算 |
| `RuntimeCatalog::compare_projects` | 不同配裝／技能的結構化差異 |
| `RuntimeCatalog::calculate_project_rotation` | 共用技能計算結果的多技能連段 |
| `RuntimeCatalog::roc_projection` → `io::roc::export` | 實際數值投影、既有 ROC 格式編碼 |
| `CalculationCatalog::calculate_resolved_combat` | 已解析且型別化的 `ResolvedCombatRequest`；不必先組 V3 JSON |

`CalculationCatalog` 是唯讀規則／來源視圖，不負責讀檔或連線。每次請求具有獨立的計算狀態與自訂技能規則，避免其他專案或執行中的目錄更新污染結果。Desktop Host 在取得不可變快照後釋放工作階段鎖，限制同時進行的昂貴計算；未來 Server 可獨立設計請求限制及排程。

同一技能在相同有效條件下，單獨與多技能計算應一致。技能專屬增傷、被動條件與觸發以穩定 ID 比對；跨技能效果必須由明確規則宣告，不透過技能名稱相似性推定。自身技能、裝備授予技能和外部隊友 Buff 分別建模。

計算不可用、部分完成及拒絕為不同狀態，請依診斷 code、severity、impact、location 及 facts 判斷，不解析錯誤文字或補假數值。比較整數差值採 i128；比較輸出的完整精度整數以十進位字串跨 IPC 傳遞，UI 不應轉回 JavaScript Number。基準為零時百分比不可用，不以 0% 代替。

官方技能 CSV 的列僅代表來源記錄，不代表已可計算。缺少主公式或明確最高等級的列保留名稱及 ID，但正式請求拒絕 `incomplete_skill_rule_source`；不預設 Lv.1 或編譯空公式為 0。若使用者明確提供完整、通過驗證的覆寫規則，可依自訂規則計算；還原官方缺漏來源時恢復不可用。

詳細輸入／輸出型別、分段比較及目前底層診斷的限制見 [CORE_CALCULATION_CONTRACT.md](CORE_CALCULATION_CONTRACT.md)。

## 4. 官方資料、規則及擴充方式

原版與 Rust 的逐檔資料來源、實際發行路徑及 updater 更新相依性，請參閱 [UPDATER.md](UPDATER.md)。

- `data/`（儲存庫根目錄）保留原專案的官方來源資料，避免複製同一套大型資料；`rust/data/official-inputs.txt` 定義正式讀取清單。
- `rust/data/json/` 存放版本化規則、相剋、體型、精煉、職業資料、技能／Buff／觸發與其他明確宣告的對照。以 `rulesets.json` 驗證資源身分與 SHA-256。新增伺服器或改版規則應建立新版本，不覆蓋其他版本語義。
- `rust/data/lua/custom/` 保留尚需原始指令表達的自訂裝備；官方解包資料仍共用根目錄 `data/`。穩定且普遍的額外計算規則直接加入對應 Rust 模組，不提前增加外掛執行環境。
- 官方資料缺漏（如符文石碑、特殊附魔、技能異動）須留下查證來源與明確補充；缺漏、歧義及非法不可混為一談。補充只使用既有穩定官方 ID 或正式自訂 ID，不能依中文名稱臆測。
- 資料讀取與執行相互獨立。查詢到一筆物品並不表示可穿戴、可附魔或其程式可執行。砲彈由明確的 Cannonball 類型、投擲物品位置與具有加農砲技能的官方職業樹建立放置規則；原本已確認的非啟用殘留砲彈不會因新註冊而計入。其他缺少武器相容證據的投射物仍回報限制。

### 維護常見需求

| 需求 | 建議新增／修改位置 |
| --- | --- |
| 官更新裝備、技能、怪物或附魔資料 | 原資料目錄及正式來源清單、IO loader；資料缺漏時先補來源證據 |
| 新的裝備效果指令 | IO Lua 語法／operand 解析、effects 語義與通用聚合、驗證及回歸；UI 由函數目錄取得合法欄位 |
| 新技能或特殊技能計算 | 正式 Skill ID、等級、職業、前置／屬性資料及 `calculation/skill_rules`、`skill_formula`、`special` 等領域模組 |
| 新增增益／料理／NPC 效果 | `rust/data/json/` 對應資料與版本清單；共用 buff / effect 執行流程 |
| 規則修正（取整、乘區、觸發、部位） | 正確的 Core 共通規則，增加可重現邊界及來源證據 |
| 新資料格式 | `io/` 解碼器與 adapter，產生穩定 typed domain 輸入；不得另寫一套公式 |
| 新工具視窗／UI | `core/tools/` 查詢或領域功能、host-core 服務、範圍化 Tauri command、UI 狀態與視圖 |
| 多國語言 | `desktop/ui/presentation/locales/` 及 ID 對應的顯示資源；未知名稱保持可辨識，不改計算 key |

## 5. 使用者介面：原版移植與本次新增的差異

以下以固定 Python 基準為比較對象，**不將原作者已有的功能、操作流程或規則列為本次新增功能**。原版的 UI 與工具已具備大量完整功能，可對照 [ItemSearchApp.py](https://github.com/reg-chen/ROItemSearchApp/blob/699d06cb35eac5f1b1651f56493b8877d01a3273/ItemSearchApp.py)、[skill_tree.py](https://github.com/reg-chen/ROItemSearchApp/blob/699d06cb35eac5f1b1651f56493b8877d01a3273/skill_tree.py) 及其他原工具。

### 原版既有功能：移植與保留（非新增）

| 原版功能 | Rust 版保留的行為 |
| --- | --- |
| 主視窗三欄、可移動分頁與欄寬、主題、選單 | 保留操作位置與流程；介面改由 Tauri WebView 呈現 |
| 多專案工作空間、複製、復原／重做、暫存、關閉提示、另存 | 保留原工作流程，格式轉換與安全寫入改由 IO/Host |
| 裝備欄位情境搜尋、全搜尋、快速定位、套用及清除 | 點擊部位直接查詢，保留既有合法部位／孔位與強制搜尋意圖 |
| 單件裝備預設、卡片、附魔、精煉、階級、符文、寵物 | 保留原部位與操作；不因改為穩定 ID 而增加操作步驟 |
| 角色素質、素質點／特性點、Job／裝備數值、HP/SP | 同一套 Core 計算並呈現原欄位 |
| 左下固／變詠、共延、冷卻、ASPD，長條與文字模式 | 保留原模式和基本頻率呈現；不是本次首創長條 |
| 獨立技能樹、職業群組、前置、自動調整技能、滑鼠提示等 | 保留原邏輯與技能配置能力 |
| 增益技能／料理、裝備授予 Buff、優先群組／其他清單與互斥 | 保留原排序依據及外部與裝備授予效果，不將其誤列為新增 |
| 函數指令編輯器及輸入提示、總體效果搜尋、套裝需求 | 移植原操作與顯示能力；不把既有搜尋或補全稱為新功能 |
| 傷害／減傷報表、技能及公式欄位、選擇怪物、正常／連續比對、多裝備比較 | 保留原有計算選項與格式意圖 |
| 多技能連段、拖移與自詠、頻率／DPS 分析 | 移植既有工具，改用共用 Rust 計算結果；仍需核對原版細節 |
| 附魔、隨機詞綴、機率編輯、改造、符文材料、怪物查詢及 Divine Pride | 保留獨立工具的資料與實際查詢／套用流程 |
| Replay 分析、RRF 匯入、原版 JSON/PNG 專案、ROC 匯出 | 保留格式與操作，改由 Rust IO 直接讀取及轉譯 |
| 視窗設定、主題、歷史、原版更新選單等 | 已接線的行為移植；原生 updater 尚未實裝 |

上表為移植範圍，不能推論每個實機細節已完全等價。

### 本次新增或明確改進（與原版區分）

| 項目 | 原版與新版差異 |
| --- | --- |
| 技能樹的呈現及規劃 | 原版職業群組為同一頁向下堆疊；新版按實際職業中文名稱分頁，沿用可取得的技能位置資料，規劃超點時顯示各階段點數差額而非一律鎖住輸入；正式計算仍依 Core 檢核。支援選用本機 Skill ID 圖示，缺少圖示不影響操作。 |
| 傷害技能選單 | 原有預設技能、等級編輯和搜尋保留；新增獨立的預設滿等／角色實際習得等級兩區，實際清單取自同一批可攻擊技能；全職查詢可區分僅攻擊技能或全部技能。 |
| 左下頻率詳情 | 原有長條及文字模式保留；增加滑鼠懸停說明裝備變詠%、固詠減秒與百分比、共通延遲百分比等，保持主要畫面簡潔。 |
| Buff 區塊與分類 | 原有優先／其他排序保留；新增技能、料理、NPC 的圖示與一般區分類分頁，以及具來源的 EP21 露那佛瑪祝福、原鑽／金鑽／黑鑽等規則（地圖怪物加成使用明確 ID）。有資料的增益提示可顯示效果及持續時間，不推定未知數值。 |
| 同情況技能同步比較 | 原版快照比較含當下技能；新版額外提供相同技能／等級重算基準與目前配裝的同步模式，仍保留跨技能普通比較。在有效同職業／伺服器情境比較；差值採精確整數，實際傷害有浮動時呈現範圍。 |
| 配裝狀態與合法性 | 新版分離使用者預填的精煉、階級與實際生效值，換裝不必反覆重填，空欄殘留值不產生數值；依 ID、物件占用與正面來源證據處理飾品與多部位服飾，避免同一件裝備重複執行。 |
| 資料格式及批次轉換 | 舊檔可匯入且原檔不在讀取時改動；新增 V3 穩定 ID 格式、英文部位代碼的單裝備預設、批次轉換預覽／確認、衝突與變更檢查、安全替換。 |
| 構造化自訂公式與函數來源 | 原版已有公式、指令及補全；新版將規則與官方來源分離，以型別化表單及獨立 ID 的 overlay 交由 Core 驗證及編譯，不要求玩家直接編輯 JSON，也不在 JS 另寫公式引擎。 |
| 分離工具及視窗品質 | 原版許多工具本來就為獨立視窗；新版統一原生 Tauri 視窗、共用 CSS／主題狀態、主題一致的緊湊確認視窗、局部渲染及 Log 診斷，減少白閃、跳動和重複標題／關閉控件。這些效果仍須 Windows 實機驗收，而非宣稱所有問題已消失。 |
| RRF/ROC 資料可信度 | 原版已有匯入與匯出；新版將 RRF 觀測轉成獨立 V3 adapter，保留未知或缺漏觀測，明確提示待檢閱；ROC 僅投影正式 Core 結果，未完成的必要數值及無外部代碼的技能不得假造。 |
| 設定、憑證、授權 | 保留原偏好設定及 DP 查詢途徑；新增明確區分 DP 金鑰工作階段及選擇記憶，使用原生憑證儲存且不回傳明文給前端；關於視窗集中版本與第三方授權資訊。 |

選用本機 `data/skill-icons/<SkillID>.png` 資源，缺少目錄或圖示時回退文字；不強制下載或散布官方圖示，圖示不影響計算。若某個原版功能尚未完全支援，列明限制，不以「重構」掩蓋差異。

原版功能對照、細部傷害欄位及 IPC 規範見 [桌面功能對照](desktop/PARITY_CHECKLIST.md)、[傷害欄位](desktop/DAMAGE_PANEL_PARITY.md) 和 [IPC 契約](desktop/IPC_CONTRACT.md)。

## 6. 舊資料與檔案格式

- 完整專案 V3 使用穩定 ID、保留空的孔位、學習技能、Buff、技能選擇、自訂公式、角色及怪物設定等；原始未能無損解讀的欄位保留證據和診斷。讀取或關閉原檔不改寫資料。
- 舊 JSON 可在明確儲存時安全轉成 V3 原檔；另存新檔保留來源。移植原版 PNG 報告另存功能：正式完整計算後，WebView 本地繪製報告圖，Native 在同一份 canonical V3 快照上寫入 PNG 專案 metadata；儲存既有 PNG 時保留格式及原檔 byte guard。計算不完整時拒絕 PNG，JSON 儲存不受影響。
- 單裝備預設不同於完整 V3：以 `名稱.<slot_code>.json` 存放於共用 `equip_presets/`，以英文固定部位代碼及數字物品 ID 儲存；名稱拒絕不安全字元與點號。載入依合法部位列出；儲存舊檔時先成功完成新版寫入，再移除對應未變更的舊檔，不因預覽刪檔。
- 左／右飾品、共用飾品與多部位服飾須由實際位置及占用證據處理，不遺失附件／備註。requested 與 effective 資料分開；缺漏不等於空欄，空欄也不是錯誤。
- RRF 觀測及 ROC 投影為不同的 IO 格式。ROC 匯出使用正式計算及官方外部代碼；未知外部代碼、自訂技能或未完成的必要數值不能假造。ROC 無法攜帶自訂公式；官方技能的公式覆寫仍可在本工具內生效。

詳細格式、轉換與不覆寫保護見 [COMPATIBILITY.md](COMPATIBILITY.md)、[EQUIPMENT_PRESETS.md](EQUIPMENT_PRESETS.md)、[LEGACY_SOURCE_EVIDENCE.md](LEGACY_SOURCE_EVIDENCE.md)。

## 7. 建置、測試及交付

開發需要 Rust 工具鏈；桌面另需 Node.js（UI 測試）、Windows 建置環境與 WebView2。Python 用於固定原版 oracle、開發時資料檢驗和打包腳本，**不是正式執行環境的依賴**。

於 repository 根目錄：

```sh
cargo fmt --manifest-path rust/Cargo.toml --check
cargo clippy --locked --manifest-path rust/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path rust/Cargo.toml
cargo test --locked --manifest-path rust/desktop/host-core/Cargo.toml
npm --prefix rust/desktop test
```

Windows 本機啟動及 release build：

```sh
cargo run --locked --manifest-path rust/desktop/src-tauri/Cargo.toml
cargo clippy --locked --manifest-path rust/desktop/src-tauri/Cargo.toml -- -D warnings
cargo build --locked --release --manifest-path rust/desktop/src-tauri/Cargo.toml
```

正式 CI 配方參見 [rust-baseline.yml](../.github/workflows/rust-baseline.yml)。它保留 Core/Host 測試、差分、fuzz 與 Windows portable 產物，整包包含 EXE、必要 WebView2 loader／runtime 前提、`data/` 及授權說明（具體檔案以 artifact 為準）。不可直接在 ZIP 中執行；需保持 EXE 與 data 相對位置。資料元件可以配合對應 manifest 獨立更新，不要求所有資料包進單一 EXE。

凍結 Python 基準為 [BASELINE](BASELINE)（`699d06cb35eac5f1b1651f56493b8877d01a3273`），不因整理後續 commit 更換。固定法則：

1. 保留真實匿名存檔、合法固定種子、預先產生的 Python 結果以及永續回歸案例。以來源與雜湊驗證快取；只快取輸入和 oracle，不快取測試通過結果。
2. 比對角色值、效果、乘區、技能分段、最小／最大傷害、取整、減傷、錯誤與診斷；不要只比最後總傷害。
3. 新發現的差異須保存來源、最小重現及首個分歧，辨識原版缺陷、來源缺漏或 Rust 缺陷。修正共通規則後保留回歸。
4. 55 份匿名舊專案中，55/55 保持 V3 往返一致；40 份原版可計算案例中 35 份等價，5 份已記錄差異，減傷 40/40、ROC 37/40。14 份為原版部位拒絕，Rust 14/14 均可完整計算；1 份空白。這是固定樣本的證據，不是全部配裝的正確性證明。
5. 例如原版技能中文子字串誤套專屬增傷、未習得技能 Lv.0 生效、空欄殘留精煉／階級、換裝後殘留砲彈等差異，已獨立記載；擴大合法配裝差分另證實「連鎖射擊」5316/5382 同名合併以及套裝雙符號字串漏計效果。保留原始 oracle，以 ID 與實際 opcode 查證，而非修改 oracle 來掩蓋差異。
6. 不將使用者未匿名化的 RRF、存檔、憑證或私人資源提交 Git。實際 Windows 視窗、輸入法、DPI、焦點、渲染、不同顯示器仍須依交付 artifact 操作驗收。

另外執行了一輪擴充驗證：3,003 組配裝包含當時全部 2,491 個可配置套裝，20 職業、3,582 件裝備及 1,134 張卡片；原比較器 2,992 組通過，11 組差異經原始 ID／opcode 複核皆屬舊版缺陷。再隨機合法學習技能及互斥合法的 Buff，逐組跑固定 10 個實際怪物，共 30,030 組 Core 回傳結果、減傷、單／多技能及狀態隔離皆通過；後續來源稽核發現其中 1,550 組包含缺少公式或明確等級的技能列，不能列為完整傷害驗證；另 512 組含合法學習技能的裝備效果與凍結 Python 差分通過。資料來源修正前的稽核結果中，另以正面附魔路徑補測 2,129 組含合法附魔的配裝，涵蓋 1,921/2,169 個本批裝備可達的附魔 ID，固定十敵人再驗 30,030 組全數完成；依實際數值變動，42 個傷害階段中 34 個在隨機條件下非中性值生效，定向驗證另確認其餘階段。來源修正後沿用同一固定配裝語料再驗 30,030 組，全部完成且無技能時間缺漏。20 職業可用的 217/217 個完整攻擊規則加上五個元素分支，合計 222/222 個真正攻擊 ID；42/42 傷害階段已確認實際生效；Core 2170610 修正後，特殊連段 5/5，特殊主公式實際 Catalog 路徑 79/90、明確宣告條件的公式執行 89/90，剩餘 10 個來源觸發缺口及一個無宣告條件的公式。固定 30,030 組重驗在連段修正前完成，連段修正另做定向回歸。這些擴充測試不是所有附魔或所有 60,060 組與 Python 傷害完全等價的證明。

詳細測試命令、限制與記錄見 [VALIDATION.md](VALIDATION.md)、[固定差異帳本](fixtures/real_build_calculation_gaps.json)。

## 8. 未完成的範圍與未來維護

- 原生 updater 與正式 HTTP Server 尚未完成。既有 Core facade 是可共用的程式庫接口，不等於公開 Web API。HTTP Adapter 應支援 Windows、Linux，新增安全的 HTTP 邊界（預設 loopback、認證、TLS／受信反向代理、CORS allowlist）、明確驗證、並行／速率／大小限制、版本化 DTO、錯誤和部署說明；不將 DP 憑證或任意本機路徑暴露給前端。舊版 Web 前端的整合須由維護者依實際 API 契約遷移。
- 部分官方資料缺漏、未解析附件、特殊規則與底層 parser/loader 的細粒度診斷仍可繼續完善；保持可追溯，不以放寬合法性或空值當作已完成。RRF 觀測支援不等於所有外部 Viewer 整合均已實作。
- 完成新增規則時採版本化資料及既有 Domain 模組；目前不引入 DLL loader、WASM 或通用 plugin runtime。真正新增服務時仍應保持 UI/Core 解耦、唯讀資料與請求 Context 獨立。
- 保留原專案及第三方資料的權利歸屬與授權；程式碼授權不自動涵蓋遊戲圖示或其他資產。選用圖示由使用者自行提供，不納入 Git／產物。

本文件描述目前 Rust 實作與驗證邊界。功能新增時同步更新相關專業文件與測試，而非重建一份臨時交接紀錄。
