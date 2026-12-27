# 後續重構驗收契約

凍結基準見 BASELINE；與 README 的既有公式契約並行，不修改上游範圍。以下是待完成工作，不能將模組級測試視為端到端完成。

1. 每次先核對分支 HEAD、最後 Actions、現有實作及測試。只重播失敗案例和必要回歸；已通過部分不重寫。已知舊版缺陷必須以原始 opcode/ID/數值/輸出證明，保留原始差異，不放行未知差異。fuzz 保存第一個分歧、完整配裝、seed、最小重現，後續固定回歸。
2. 玩家輸入與單次計算衍生狀態分離；配裝與職業切換不得殘留 enabled/used skills、metadata 或素質。prepass、正式 pass、套裝在同一輪共享必要狀態。以穿裝→脫裝→重算及職業/配裝切換與 fresh Context 比較。
3. Type/Stat 單一結構化解析來源，位置、空值、缺漏、錯誤一致；Lua AST→語義指令→執行→效果聚合→公式分層。裝備、套裝、技能、攻擊觸發共用效果模型。
4. 完成技能/備註/觸發階段、衍生素質、ASPD、後延遲、冷卻、前後 ATK/MATK、特殊技能及傷害。逐階段比對輸入、乘區、取整前後、中間值及結果；中間錯誤即失敗。法系、物理、邊界值、特殊分支固定 regression + 合法配裝 fuzz。血量系例外先標記再審，未驗證不得宣稱完整。已接線的模組級差分涵蓋角色素質、HP/SP、ASPD、詠唱/後延遲/冷卻及 Stage17 基礎前後 ATK/MATK、精煉、CRI、目標 DEF/MDEF/RES/MRES；傷害各乘區與單分段（含 d_b、盾牌）已有獨立差分，技能資料/公式、分段計畫與總傷害已有模組級差分；已接上主動/被動技能及依 total stat 延後的 Buff 聚合；仍需接上槽位備註、裝備觸發、正式 Build facade 及真實 Build 全程差分。技能資料應可依 ID 編輯/新增、替換與移除，保留原版 CSV Editor 與單次 formula_override 功能契約；公式不是 Rust 硬編碼，僅由 Core 的受限語義執行。
5. 原始匿名 Legacy JSON 經正式 adapter 解析 ID 型 Build；不得預先轉換 fixture 迴避相容性。依官方 ID、宿主、部位、附魔資料辨識，歧義報錯。舊 JSON→Rust 計算→v3 新檔→重讀→再算，PNG 外層格式保留，獨立 .roc 匯出，原檔不可覆寫。已獲使用者確認的名稱：22周年紀念(雙重) 對應 313524；瘋狂兔寶寶-LT 的技能後延遲Lv.3 對應 310853（不能誤取 4950）；P.S. 人類備註不是數值效果。這四份樣本尚待正式相容驗收再納入；既有 55 份匿名舊 JSON 保留。
6. 穩定的額外 Python 邏輯直接移植 Rust；高頻變動的資料/可表達規則優先 Lua，純數值/ID 查表使用版本化 JSON；屬性、體型、DEX 武器分類、精煉係數、職業素質/HP/SP/ASPD 表自外部載入唯讀共享，不能以中文為計算 key。以 ID、型別與階段規則介面擴充，版本化輸入/輸出及錯誤；不得任意寫全域狀態或繞過公式。未來確有獨立更新需求且 Lua 不適合，才考慮 Rust crate DLL/SO 等形式；現在不預建 loader、WASM、worker。成熟規則納入 Core 時避免重複執行。驗收增加/替換/移除特殊規則不需改共用公式，其他角色所有結果不變。
7. Core 獨立於 Tauri/WebView2，readonly catalog/rules 可給桌面/伺服器共享，每請求獨立 Context；不每請求重載/解析資料或 spawn bin。暫不做線上 API 相容。UI 由使用者另交 dot 實作，Rust Core 僅提供 typed commands 與集中語資所需的資料/介面契約，不引入 Tauri/WebView2；正式執行不依賴 Python，Python 僅開發/CI oracle。
8. CI 固定 Cargo.lock、--locked、Cargo/pip cache；允許按完整 identity 鎖定並逐次完整性驗證的固定 evaluation Python oracle 與合法固定 seed 配裝的原始 Python snapshot 快取；每輪完整重算 Rust，regression 仍即時執行，真隨機結果不快取。完整公式移植後恢復每輪新 seed，期間可手動追加。不得快取測試結果或跳過必要測試。維持 fmt、Clippy、單測、差分、fuzz、Windows release build、artifact。每階段以可追溯 commit 驗收，不無限重試。

## 分工

本分支專注計算與 domain：typed Build 輸入/輸出、技能/Buff/觸發與合法性、共用 facade、比較與多技能連段的核心能力。Dot 於 `refactor/rust-handoff`（交接基準 `a708985bff5312942c8139a278534fcb0c17a7a9`）負責 IO/Tools、資料目錄、Desktop/IPC、Core 結構及整合驗收。必要介面可選擇性採用該分支實作；不全面合併、不修改更新器、不以假驗證放行。

### Buff 接線

採用 handoff 的 schema 1 `buff_entries.json` 原始 205 個 stable custom IDs（baseline 暫存於 `rust/data/`）。兩個慈悲術的 AddExtParam 呼叫補上缺少的外層右括號，凍結 Python 未改，oracle 逐字核對修正及原計算結果；Dot 整合時須同步該資料及 registry digest，不雙載 JSON 和 Python/Lua 版本。42 筆被動技能由原始 `data/skillbuff.lua` 載入，兩者共用 AST、語義、執行與聚合。公開入口 `BuffCatalog::load/read`、`BuffId`（serde custom:32 hex）、`LoadoutCatalog::evaluate_character_with_buffs(CharacterEvaluation, &BuffCatalog, &mut Context)`；保留原 equipment-only 入口。結果包含 prepass、selected/passive/deferred 報告、after_equipment/before_deferred/final stats、完整 numeric buckets 與每輪 Context。源頭 `EffectOrigin` 區分 Item/Buff/PassiveSkill，取代原 report/instruction 的 item 欄位；既有 handoff IPC/IO 無依賴該欄位。固定 333 組凍結差分涵蓋全部 selected、42 passive × 3 等級、跨階段 GUSklv、移除裝備及技能後與 fresh Context 一致。尚未完成實際 Build 的槽位 notes、skill/attack triggers、完整合法性與相容入口。
