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
  Desktop Host / CLI、未來 HTTP Adapter
            ↓
  Tauri WebView、工具視窗、ROC 匯出
```

Lua 語法解析屬於 IO；實際效果語義與執行屬於 effects/Core。RRF 解碼也在 IO，而重播統計、HP、狀態和來源歸因是觀測分析，並非用傷害公式反推觀測。裝備與技能查詢可在不執行完整傷害計算的情況下使用同一份 Catalog。

RRF 的非戰鬥 EFST 清單由 `rust/data/json/replay_noncombat_statuses.json` 版本化管理；以台服 `EFSTIDs.lua`、物品描述與客戶端特效資料審查。純外觀與郵件／掉寶／經驗觀測保留原始 ID，不產生計算缺漏警告；有實際 Buff 規則的狀態優先依 Core 處理，未知及會影響戰鬥的狀態仍提示。HatEffect、物品、技能與 EFST 屬不同 ID 域，不可混用。選定 Buff 等級由 `details.selected_buff_levels` 儲存，Core 優先解析明確等級，其次已確認習得／裝備授予，最後舊版手動預設；不改寫習得技能。RRF 的當前／最大 HP、SP 使用第一個自身輸出傷害封包前的 ZC_PAR_CHANGE（5/6、7/8）及已知初始最大值取樣；只有有效配對寫入原有 HP/SP 百分比，正值百分比採上取整以保留能量外套的整數門檻，原始數值保留並可由 UI 滑桿調整。

桌面端維持「使用處 → 共用擷取／呈現接口 → IO」的依賴方向。`state/display-names.js` 只保留主視窗缺少名稱時所需的物品／怪物批次快取與單一 generation；已帶名稱的正式 DTO 使用共用格式化函數，不建立另一份非同步查詢狀態。技能查詢以 `SkillIndex::identity_by_id` 回傳來源索引物件，名稱與代碼各自檢核歧義，技能選擇器及描述共用，不再掃描全表。快取與 IO 分離，已含型別資料的 DTO 不重複查詢。Rust 的穩定官方 ID 與 custom ID 共用字面解析／格式化，存檔及舊效果識別的相容政策保留在對應領域。外部資料庫連結由 `native-host.js` 的 `database.open` 統一分流至各具權限範圍的 IPC，再由 native `Provider::public_url` 決定網址；前端不拼接任意 URL，也不讀取憑證。平台應用資料根目錄由 `app_paths.rs` 解析，固定檔名及視窗配置路徑由 `host-core/io_paths.rs` 管理；怪物導航 `Navi_Mob` 由單一資料解析器產生名字及地圖分佈，名稱、預設、搜尋與地圖結果使用 Host 共用語系及來源優先序；繁中／英文皆可搜尋，顯示以介面語系優先，缺少時才回退。已有完整本機與 provider 快取優先於僅具名稱的導航候選，避免高 ID 快取被下拉上限截去；首次未命中 ID 僅讀取對應有界本機快取（名稱查詢不做全目錄掃描、不新增網路請求）。既有目錄、檔名、快取隔離及 updater 契約不變。

技能圖示與隨程式發行的第三方授權檔由 Host 的 `io_paths`／`local_assets` 解析及使用共用有界讀檔；視窗幾何仍屬桌面呈現狀態。正式檔案、選擇檔案及 ruleset 共用 Core IO 有界讀取 primitive；各類來源維持原權限及快照／版本驗證。Tauri 各獨立視窗共用本機建立、焦點及第一次顯示流程，scope/token 檢查仍由各工具所有。Core IO 的 PNG chunk parser 統一結構、邊界與 CRC 驗證，專案與技能配置 metadata、報告光柵及圖示仍採各自政策，不因共用 parser 改變檔案格式。所有前端入口共用 DOM factory 與語系偏好存取。

桌面資料具有兩個生命週期：Catalog generation 擁有共用不可變 Core 快照與輕量附魔洞位／詞綴目標索引；完整查詢 CatalogService 首次使用時依同一來源指紋載入，相關原生視窗最後一次關閉即釋放常駐強引用，進行中請求獨立持有快照，目錄切換使舊回應失效。名稱索引以 Arc 共用、修改才複製；不新增本地 DB。project scope 擁有草稿相關 registries、timer、工具綁定與預覽，關閉即釋放。Core 投影移速狀態互斥、取消與目標條件，UI 不再獨立判斷。所有選檔與預設共用同目錄暫存 writer；建立新檔採原子 no-clobber，覆寫採原檔 bytes guard 與原子 rename（非 OS CAS）。RagnaPlace 到期快取讀取時清除，啟動時僅執行有界清理，保留使用者正式儲存資料。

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

計算不可用、部分完成及拒絕為不同狀態，請依診斷 code、severity、impact、location 及 facts 判斷，不解析錯誤文字或補假數值。比較整數差值採 i128；比較輸出的完整精度整數以十進位字串跨 IPC 傳遞，UI 不應轉回 JavaScript Number。基準為零時百分比不可用，不以 0% 代替。 即時減傷、比較基準及工作表共用 `DefenseView`：精確 i64 以字串傳遞、f64 保持數字，減傷基準的磁碟格式與公式不變；技能輸入的精確整數投影也同時供即時計算、配裝比較及同步比較使用。傷害與減傷基準共用有界 JSON 讀寫 primitive，各自保留原 schema、驗證及互相獨立的狀態。傷害比較基準唯一來源為 native 保存的完整專案及報告；舊瀏覽器報告不含可重建之專案，不能作為正式基準，原歷史資料不刪除。

官方技能 CSV 的列僅代表來源記錄，不代表已可計算。缺少主公式或明確最高等級的列保留名稱及 ID，但正式請求拒絕 `incomplete_skill_rule_source`；不預設 Lv.1 或編譯空公式為 0。若使用者明確提供完整、通過驗證的覆寫規則，可依自訂規則計算；還原官方缺漏來源時恢復不可用。

Core API 契約：
- `CalculationCatalog<'a>` 持有同一已載入的不可變規則快照；`LoadedCalculationSources: Sync` 只讀穩定 ID，不能在計算期間讀檔、上網或共享使用者可變狀態。`ResolvedCombatRequest` 由型別化 `CharacterRequest`、`ResolvedBattleTarget`、有序 `SkillUse`、`DamageModifiers` 構成；已解析目標的 ID 必須與 Build.target 一致，不同時傳入另一個 CharacterRequest.target。空選擇為素質計算，不製造傷害；每次請求獨立 Context 與使用者規則 overlay。
- `CombatComparison::between` 只接受完整已求值報告；按請求序、Skill ID、等級、原始 segment label／round／occurrence 與 AttackKind／Stage／Operation 配對，未配對值明確 unavailable，不能補零或重跑歷史公式。`NumericDelta.absolute` 為 `DeltaAmount::Integer(i128)`、Decimal(f64) 或 Unavailable，relative_status 可為 available／zero_baseline／not_applicable。完整整數十進位字串，浮點乘區保留 f64；效果精確 numerator/divisor 與 display-only decimal 分開。一般比較保留實際已儲存報表，明確同步比較才能重算相同技能／等級。
- `Issue` 提供 code、Severity、Impact、Location、Facts；optional timing 不等同 incomplete damage。角色、戰鬥、專案、比較及 ROC 錯誤均經型別化外層診斷；底層 parser/loader 尚有來源錯誤文字，不應以解析字串決定邏輯。無效專案不走替代假想計算器。

## 4. 官方資料、規則及擴充方式

原版與 Rust 的逐檔資料來源、實際發行路徑及 updater 更新相依性，請參閱 [UPDATER.md](UPDATER.md)。

- `data/`（儲存庫根目錄）保留原專案的官方來源資料，避免複製同一套大型資料；`rust/data/official-inputs.txt` 定義正式讀取清單。
- `rust/data/json/` 存放版本化規則、相剋、體型、精煉、職業資料、料理／常駐 Buff 與其他明確宣告的對照；自訂裝備及攻擊／技能觸發沿用根目錄 `data/USER_*.lua` 原始結構，技能 Buff 由 `rust/data/lua/custom/skill_buffs.lua` 維護。以 `rulesets.json` 驗證資源身分與 SHA-256。新增伺服器或改版規則應建立新版本，不覆蓋其他版本語義。
- 自訂 Lua 僅單一維護源；IO 優先解析穩定 ID，必要時相容唯一舊中文名稱，Core 不以名稱作 key。移速、物理命中、技能暴擊、技能修正及補全五份 JSON 由同一正式 schema v1 外部規則集載入與檢核，不需重編即可更新資料；計算公式仍在 Rust 領域模組。
- 官方資料缺漏（如符文石碑、特殊附魔、技能異動）須留下查證來源與明確補充；缺漏、歧義及非法不可混為一談。補充只使用既有穩定官方 ID 或正式自訂 ID，不能依中文名稱臆測。
- 資料讀取與執行相互獨立。查詢到一筆物品並不表示可穿戴、可附魔或其程式可執行。砲彈由明確的 Cannonball 類型、投擲物品位置與具有加農砲技能的官方職業樹建立放置規則；原本已確認的非啟用殘留砲彈不會因新註冊而計入。其他缺少武器相容證據的投射物仍回報限制。

### 維護常見需求

| 需求 | 建議新增／修改位置 |
| --- | --- |
| 官更新裝備、技能、怪物或附魔資料 | 原資料目錄及正式來源清單、IO loader；資料缺漏時先補來源證據 |
| 新的裝備效果指令 | IO Lua 語法／operand 解析、effects 語義與通用聚合、驗證及回歸；UI 由函數目錄取得合法欄位 |
| 新技能或特殊技能計算 | 正式 Skill ID、等級、職業、前置／屬性資料及 `calculation/skill_rules`、`skill_formula`、`special` 等領域模組 |
| 新增增益／料理／NPC 效果 | 技能增益採 `rust/data/lua/custom/skill_buffs.lua`；料理、常駐及 NPC 效果採 `rust/data/json/buff_entries.json`，共同更新版本清單；共用 buff / effect 執行流程 |
| 規則修正（取整、乘區、觸發、部位） | 正確的 Core 共通規則，增加可重現邊界及來源證據 |
| 新資料格式 | `io/` 解碼器與 adapter，產生穩定 typed domain 輸入；不得另寫一套公式 |
| 新工具視窗／UI | `core/tools/` 查詢或領域功能、host-core 服務、範圍化 Tauri command、UI 狀態與視圖 |
| 多國語言 | `desktop/ui/presentation/locales/` 及 ID 對應的顯示資源；未知名稱保持可辨識，不改計算 key |

## 5. 使用者介面：原版移植與本次新增的差異

以下以固定 Python 基準為比較對象，**不將原作者已有的功能、操作流程或規則列為本次新增功能**。此凍結基準為原版 main（59f97f1）之後本 fork 的既有增益 PR commit，非原作者 main 的 HEAD。原版的 UI 與工具已具備大量完整功能，可對照 [ItemSearchApp.py](https://github.com/reg-chen/ROItemSearchApp/blob/699d06cb35eac5f1b1651f56493b8877d01a3273/ItemSearchApp.py)、[skill_tree.py](https://github.com/reg-chen/ROItemSearchApp/blob/699d06cb35eac5f1b1651f56493b8877d01a3273/skill_tree.py) 及其他原工具。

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
| 視窗設定、主題、歷史、原版更新選單等 | 已接線；原生 updater 支援暫用分支資料及發行產物 |

上表為移植範圍，不能推論每個實機細節已完全等價。

### 本次新增或明確改進（與原版區分）

| 項目 | 原版與新版差異 |
| --- | --- |
| 技能樹的呈現及規劃 | 原版職業群組為同一頁向下堆疊；新版按實際職業中文名稱分頁，沿用可取得的技能位置資料，規劃超點時顯示各階段點數差額而非一律鎖住輸入；正式計算仍依 Core 檢核。支援選用本機 Skill ID 圖示，缺少圖示不影響操作。 |
| 傷害技能選單 | 原有預設技能、等級編輯和搜尋保留；新增獨立的預設滿等／角色實際習得等級兩區，實際清單取自同一批可攻擊技能；全職查詢可區分僅攻擊技能或全部技能。 |
| 左下頻率詳情 | 原有長條及文字模式保留；增加滑鼠懸停說明裝備變詠%、固詠減秒與百分比、共通延遲百分比等，保持主要畫面簡潔。 |
| Buff 區塊與分類 | 原有優先／其他排序保留；新增技能、料理、NPC 的圖示與一般區分類分頁，以及具來源的 EP21 露那佛瑪祝福、原鑽／金鑽／黑鑽等規則（地圖怪物加成使用明確 ID）。有資料的增益提示可顯示效果及持續時間；多地圖怪物依實際地圖分組、保留重疊及未知地圖。Lua 由 Core 解析為型別化指令，桌面共用效果標籤及既有指令中繼資料組裝條件、運算式、技能／部位名稱的可讀提示；已勾選效果取正式執行報告，被動與勾選效果分列，未勾選不推定未知數值。原始指令仍供診斷，不顯示於一般提示。 |
| 同情況技能同步比較 | 原版快照比較含當下技能；新版額外提供相同技能／等級重算基準與目前配裝的同步模式，仍保留跨技能普通比較。在有效同職業／伺服器情境比較；差值採精確整數，實際傷害有浮動時呈現範圍。 |
| 配裝狀態與合法性 | 新版分離使用者預填的精煉、階級與實際生效值，換裝不必反覆重填，空欄殘留值不產生數值；依 ID、物件占用與正面來源證據處理飾品與多部位服飾，避免同一件裝備重複執行。 |
| 資料格式及批次轉換 | 舊檔可匯入且原檔不在讀取時改動；新增 V3 穩定 ID 格式、英文部位代碼的單裝備預設、批次轉換預覽／確認、衝突與變更檢查、安全替換。 |
| 構造化自訂公式與函數來源 | 原版已有公式、指令及補全；新版將規則與官方來源分離，以型別化表單及獨立 ID 的 overlay 交由 Core 驗證及編譯，不要求玩家直接編輯 JSON，也不在 JS 另寫公式引擎。 |
| 分離工具及視窗品質 | 原版許多工具本來就為獨立視窗；新版統一原生 Tauri 視窗、共用 CSS／主題狀態、主題一致的緊湊確認視窗、局部渲染及 Log 診斷，減少白閃、跳動和重複標題／關閉控件。這些效果仍須 Windows 實機驗收，而非宣稱所有問題已消失。 |
| RRF/ROC 資料可信度 | 原版已有匯入與匯出；新版將 RRF 觀測轉成獨立 V3 adapter，保留未知或缺漏觀測，明確提示待檢閱；ROC 新增蘭格原生格式的各部位裝備、卡片／附魔及技能、Buff 資料映射，以已計算的來源效果補足接收端缺漏，而非將全部增幅塞進一個頭上欄位。舊投影仍留為凍結回歸；未完成的必要數值及無外部代碼的技能不得假造。 |
| 設定、憑證、授權 | 保留原偏好設定及 DP 查詢途徑；新增明確區分 DP 金鑰工作階段及選擇記憶，使用原生憑證儲存且不回傳明文給前端；DP／RagnaPlace 可各自設定金鑰並選擇供應商；關於視窗集中版本與第三方授權資訊。 |

選用本機 `data/skill-icons/<SkillID>.png` 資源，缺少目錄或圖示時回退文字；不強制下載或散布官方圖示，圖示不影響計算。若某個原版功能尚未完全支援，列明限制，不以「重構」掩蓋差異。

原版功能對照、細部傷害欄位及 IPC 規範見 [VALIDATION.md](VALIDATION.md) 和 [TECHNICAL_OVERVIEW.md](TECHNICAL_OVERVIEW.md)。

## 6. Host、IPC 與工具邊界

Tauri 僅允許原生檔案選擇、opaque session/tool token、明確命令與各視窗 capability。權限清單在 `desktop/src-tauri/capabilities/`、`build.rs` 及 `desktop/ui/adapters/native-host.js`。renderer 無 generic 檔案、shell、任意程序、視窗／外部 URL 權限。Host 對來源檔案、scope 與狀態快照負責；每個計算獨立 Context，鎖只涵蓋快照建立，不跨完整運算。窗位、語系、主題、個別分組 TIP 與延遲勾選屬偏好而非專案欄位。Controller 分工：project 管開存與生命週期；workspace 管工作區、結構及分頁；equipment 管配裝／合法候選；damage 管輸入／比較；projection 管正式回傳／Buff；tools 管獨立視窗與回傳 scope。共用 DOM factory、ID formatter、語系、cache 及 presentation，不逐頁特寫規則。所有可編輯 input（不論 type 或有無值）、select、textarea 及實際可互動的自訂調整控件均使用共用主題 hover 邊框；checkbox／radio 在本體、range 在實際軌道及滑塊呈現，唯讀與停用不高亮，鍵盤焦點與 hover 分開。不允許局部 CSS border 蓋掉共用狀態；checkbox／radio 的等寬等高及 padding 由共用樣式管理，頁面文字欄位尺寸不得套到這兩種控制項。

- `search_choices` 使用 `placementMode: strict|forced` 及 `eligibleOnly: true`，由 Core 回傳 forced、placementIssues 及 `occupiesOffhand`。強制模式可忽略部位／洞位但不忽略身分、職業／等級及結構條件；雙手武器清空並隱藏副手，以一筆可復原操作套用。無本體附件、ROC／PNG／JSON 格式及預設見 [COMPATIBILITY.md](COMPATIBILITY.md)。
- 裝備/附魔成功套用清除目前選擇；單件效果及套裝依 Core 實際來源索引呈現，套裝名稱缺漏時用成員名稱。查詢工具無配裝寫入權限；只有 scope/token 與原專案、槽位、洞位匹配時才允許已確認的單筆 undoable patch。
- `selectedBuffLevels` 以真實 Buff ID 對應明確等級，Core `levelPolicy/resolvedLevel` 優先明確值、再已習得／授予、最後舊預設；不自動啟用未勾 Buff。`calculation.energyCoat` 回傳減傷百分比及每次受擊 SP 消耗百分比的十分之一（`sp_cost_tenths_percent`，非技能 SP 消耗）。HP/SP 長條直接調整比例，HPSP 只展開最大值覆寫。
- RRF 匯入／檢視分離：原始封包、時間與未知資料保留，取第一筆自身實際輸出傷害前的狀態，不把後續 Buff 補進去；特性點缺漏依共享素質預算顯示一次非阻擋提示，純視覺狀態不警告。技能表保留外部技能觀測但不計點；可用同一 allocation schema JSON/PNG 輸出。
- 怪物資料原生供應者 Divine Pride（預設）或 RagnaPlace（TWRO renewal）；金鑰可各自記憶於 Windows Credential Manager，只回傳設定狀態。固定 HTTPS、限制速率與回應容量、無 redirect 或跨提供者 fallback。只由使用者要求查詢；部分結果不能偽裝完整，手動改值成獨立目標，不能繼承官方 ID。完整 DP 回應可確認寫入本機 `monster/<id>.json`；RagnaPlace 24h cache 與正式資料分開。外部連結由 native 確認與組裝。
- 原生技能配置圖、報表、自訂封面、視窗範圍及工作區復原的格式限制集中見 [COMPATIBILITY.md](COMPATIBILITY.md)。使用者提供的技能圖示與第三方授權檔由固定路徑、有界讀取及 CRC 驗證。

### 查詢工具

查詢使用一次載入的共用 Catalog，ID／名稱來自相同來源索引；附魔 target、route、detail 皆保留真實來源 ID、實體洞位及 occurrence-level 證據。Lapine box 保留穩定原始 key，Reform owner 為控制物品的 `REFORM_TAB_ITEM::<id>`；隨機選擇使用系統亂數經 Core 已驗證機率管線，Listed/只有明確輸出而缺機率的表不開啟隨機。原始 V2 機率儲存及未知欄位保留。

手動 N 洞：依實體卡槽數決定卡片或附魔，卡片按部位，附魔按所有已知部位集合反查同一合法性 Catalog；一般頭上中下、服飾及影子分開。裝備旁「附魔」按鈕仍只顯示精確宿主與格位；官方 EnchantList 優先，NPC 補充不覆寫既有資料。沒有完整來源不臆造合法性。純精煉 Lapine 由版本化 ID 清單排除詞綴工具。

獨立物品查詢保留完整目錄、名稱／ID／說明、部位與武器類型分類及唯讀相關事項反向索引；寵物蛋與兌換券不混淆。所有項目連結以穩定 ID 經原生 scope，支援分頁、有界索引，未確認 ID 不建立關聯。不掃描全站資料、不背景下載。單怪物掉落物僅讀取選定 ID 的已有本機資料／快取，或依使用者要求一次請求。普通、MVP、地圖限定分開，未知機率與數量不補零；[Divine Pride API](https://divine-pride.net/tools/api-doc) 的 probability 小數比例與 [RagnaPlace OpenAPI](https://api.ragnaplace.com/v1/openapi.json) 的 chance 萬分之一分開轉譯；RagnaPlace 為使用者自備金鑰、非商用，依[使用條款](https://ragnaplace.com/en/terms)。來源、限制與補充資料見 [UPDATER.md](UPDATER.md) 及 [規則證據](LEGACY_SOURCE_EVIDENCE.md)。

## 7. 維護與驗證

- 入口與建置：[README.md](README.md)；資料更新及檔案對照：[UPDATER.md](UPDATER.md)；實體資料格式：[COMPATIBILITY.md](COMPATIBILITY.md)；公式、來源缺漏與查證：[LEGACY_SOURCE_EVIDENCE.md](LEGACY_SOURCE_EVIDENCE.md)；固定回歸、真實匿名樣本與實機 QA：[VALIDATION.md](VALIDATION.md)；效能實證：[PERFORMANCE_AUDIT.md](PERFORMANCE_AUDIT.md)。
- 原作者凍結 Python 基準 `699d06cb35eac5f1b1651f56493b8877d01a3273` 必須保留；不因重構、歷史整理或效能而重新產生預期值。新功能與既有原作者功能區分，原始資料缺漏有正式來源才補，固定回歸精確比對，遊戲實測容許誤差 <0.1% 不放寬 oracle。私人 RRF、原始檔名、憑證不入庫。

## 8. 未完成範圍

原生 updater 已實作，來源暫指向 rust-baseline；正式 HTTP adapter 尚未實作。Core facade 不是 public HTTP API。未來 Windows/Linux HTTP 服務須採 immutable Catalog + per-request Context、自訂規則與請求隔離；預設 loopback，非本機明確選擇，驗證 TLS／反向代理／認證、CORS allowlist、請求大小／速率／排隊與逾時限制、錯誤資訊不暴露路徑、憑證、原始檔。不可提供任意檔案路徑、遠端 Lua 執行或無界上傳，也不在 renderer 暴露供應者金鑰。規則與資料版本、型別診斷均為明確 API 契約。其他缺乏來源的規則、部分 RRF 觀測及選用 viewer 整合仍須有實證後才實作，不因缺漏補零或放寬驗證。


### 附魔材料試算

附魔查詢工具以「試算消耗」開啟唯讀計畫。由使用者設定同一裝備、路線、階級、各洞目標與初始附魔；目前配裝提供可修改的初始值，全白基準只清空附魔（階級不變）；獨立開啟預設僅計算全白，勾選設定基底才新增自訂附魔基準，Core 不試跑隱藏基準。每洞依合法路線獨立選擇指定或隨機，按下數學試算或真實模擬才呼叫 `catalog_enchant_budget`，不更改配裝、不自動計算。Core 使用正式表 ID、Item ID 及該裝備的原始附魔 occurrence，檢查前置洞位與升階鏈；同一洞的路徑使用該洞選定模式，不跨模式拼接；不同洞可混用指定與隨機。找不到合法路線或存在未確認材料／等長歧義路線時不回傳該模式。隨機使用所選階級的官方權重及已驗證的基本成功率，不混合其他階級。真實試跑逐次抽取，未達目標即逐次重置至成功，清空整件並重走全白目標鏈。數學試算依同一狀態流程計算包含重置、重做與指定材料的期望；指定成功不耗用亂數。不能重置或無法重建所選目標時不提供完整隨機結果；真實試跑不設固定次數上限，由 Host 單一背景 worker 按時間讓出 CPU，支援使用者中止及視窗關閉釋放；未達目標、中止或數值溢位不假報成功。「不指定」接受該洞的任何已驗證合法結果，仍執行附魔並消耗材料；「不附魔」只在官方順序的尾端停止，後續洞不執行。材料與 Zeny 按穩定身份聚合，既有目標不重複計入。各行為依洞位、起始／目標 Item ID、模式及實際機率累計執行、成功、失敗次數；期望值與試跑以同一重走流程計算。每筆真實模擬的運氣評價以該行為實際成功率相對於官方機率之 ±2% 判斷，不將下游重置造成的重跑誤判為上游臉黑；必定成功的行為不評價。結果暫存同一計畫的上次消耗，與數學期望以材料 ID 逐項比較，±2% 內視為接近。材料、執行次數等跨 IPC 使用十進位字串；物品查詢以 Item ID 左連接稀疏價格表，按儲存才寫入單項大於 1 的整數 Zeny 價格，輸入 0 或留空儲存移除；未定價材料標示「（未定價）」並以 0 計入報表，前端以 BigInt 精確換算。首次有效投影完成時才揭幕啟動動畫；長試跑共用動畫呈現層，300ms 後才顯示，不影響中止操作。

### 精煉／階級強化試算

獨立唯讀工具以 [台服官方精煉＆強化指南](https://ro.gnjoy.com.tw/Notice/Guide_View?id=216542) 的七份表格（測試者提供原圖）及本機 iteminfo_new.lua 物品 ID 為準；refinement_budget.json 是 manifest 管理的外部規則，不會讀取其他伺服器資料或改寫傷害公式。一防／一至四武、二防／五武的合法礦石、祝福、券、專屬材料、退階及爆裝規則由 JSON 決定；最佳化的不可爆約束由 Core 排除有爆裝風險的候選，並提示高段豁免；二防／五武 +7～+13 可依合法候選選擇鐵匠祝福。自動基底以 N+0 裝備價格及取得策略計算完整重建成本，手動基底使用指定品階及精煉度的成品市價；影子預設不用槌子，以 +4 基底、無祝福，失敗依表爆裝或降一；目標 +7 以上可勾選使用忽克連影子精煉鎚（23436），自 +0 起敲至 +7 或以上再按目標使用礦石。TWRO 使用者提供之 11 項機率（+0 為 0%，共 100.000%）及安全 +0～+4 礦石規則納入 refinement_budget.json。每次敲擊重新抽出絕對精煉，達到或超過門檻才切換礦石；低於門檻再次敲擊、爆裝重購 +0 後重跑、超過最終目標直接達成。升 D 選 +9／+10／+11、升 C 選 +10／+11、B/A 固定 +11；只採不爆裝的五倍材料與 Zeny，成功階級增加且精煉歸零，不計庇佑乙太星塵。未提供一般精煉手續費的官方圖表，不另填入推測的費用。

Core 使用具型別的（階級、精煉值）狀態及官方材料規則，同一多結果吸收狀態圖計算數學期望與實際逐次亂數試跑，包括槌子回傳分佈、退階、重購及後續礦石。Host 以共用 BudgetTrials 管理單一 cancellable worker 與節流；IPC 只允許工具選擇已驗證 profile、起迄值、逐級合法礦石、祝福開關及升階門檻，不允許傳入自訂機率。耗材及購買基底數量採十進位字串，前端共用附魔材料單價與 BigInt 計價、整數 Zeny 逐項計價、每項成功／原地失敗／退階／爆裝次數及期望比較，與附魔共用逐階成功率運氣判斷；精煉數學試算於輸入變更後自動重算，亦可強制重算；最低期望成本、最低期望操作次數各可鎖定策略，雙策略比較同時求解兩種目標且唯讀，各自保留完整策略簽章，真實模擬必須採用對應目標的簽章。各結果以相同材料 ID、精確有理數計算差值，再格式化顯示；正負差值使用全域可自訂主題色，運氣圖示不變。附魔仍由使用者手動觸發試算。官方數字與行為依據均由此資料檔維護，更新時重新產生 manifest。交換配方獨立於精煉規則，以 exchange_recipes.json 管理 15 筆乙太材料配方；Core 以穩定 ID 展開底層材料與 Zeny 費用，使用者可從物品查詢統一設定價格（裝備為 +0／N 階），精煉試算可設定兌換優先或單價優先，缺少優先來源的價格時回退另一來源；兩種試算在運算前列出可點擊的實際材料價格，價格更新時重新求解受價格影響的精煉最佳化，其他報表依新價格重新計價。影子裝備可依正式 ID 選用或留空，自動求解由 Core 計算無槌 +4 基底取得及重建的實際成本；自訂路徑可手動覆寫基底價格。附魔材料單價依合法路線於試算前顯示；每一洞按實際目標路徑決定可用模式，只有裝備品階確實改變附魔配方或機率時才顯示品階選擇。
