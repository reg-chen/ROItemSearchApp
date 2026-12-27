# ROItemSearchApp Rust 重構 Roadmap

基準取自 reg-chen/ROItemSearchApp 的 feat/skill-buff-triggers，唯一版本見 [BASELINE](BASELINE)。程式、TWRO 資料與公式一併鎖定。原作者 z2911902/ROItemSearchApp 的新功能待等價驗收後才移植。每筆記錄 upstream 起訖 SHA、變更路徑、相依資料、受影響職業、驗收案例與對應 Rust commit。先以舊基準重現差異，再獨立審查預期值更新。

## Phase 0　契約與基準

- [共用型別](src/lib.rs) 先涵蓋裝備、技能、目標與名稱解析。官方 ID 為各資料表的正整數，0 表示空位，落盤用 null。自訂 ID 建立時產生 UUID，複製或改名保留原值。名稱只供搜尋與顯示。匯入依區服、類別、部位與資料版本篩選，找不到或多筆時回報欄位路徑、原值與候選 ID，等待使用者選擇後才寫入。
- 原生 JSON 採以下 v3 草案。沿用 CharacterBuild metadata，停用以名稱為索引的平面欄位。官方參照為數字，自訂參照為 custom: 加 32 位小寫十六進位 UUID。各欄位決定 ID 類型。卡片與附魔依孔位排列，保留空孔。觸發狀態以來源類型、來源 ID、部位與穩定規則代碼識別。未支援版本與無法表示的欄位須報錯並保留原檔。

```json
{
  "_roitemsearch_build": {"schema":"ROItemSearchApp.CharacterBuild","version":3},
  "region":"TWRO",
  "job_id":4307,
  "stats":{"base_level":200,"str":90},
  "equipment":[{"slot":10,"item":400039,"refine":12,"grade":4,"cards":[300066],"enchants":[]}],
  "skills":[[45,5]],
  "target":null,
  "_roitemsearch_combat":{"triggers":[]}
}
```

- Legacy adapter 接收 v0 平面、v1、v2，匯出預設 v2，依要求產生無 metadata 的舊格式。PNG 沿用 ROItemSearchProject iTXt、UTF-8、外層 version 1 與 project，驗 CRC。外層版本與角色版本獨立。
- Web 相容邊界以凍結的 ro_core.py 為準。normalize_character_build_payload 預設省略 metadata 並保留 combat，calculate_character_build(build, *, runtime, ...) 由服務端注入 runtime，沿用舊欄位、警告、空值與錯誤語意。Stage17DamageRequest 僅供核心內部使用。切換前與作者逐條核對 HTTP 路由、狀態碼、錯誤 body 與實際請求回應，錄製匿名樣本並在雙版本重放，通過後才切換。
- 在 rust/ 執行 cargo test。Python 3.12 安裝基準 requirements.txt 後執行 python verify.py <基準 checkout 路徑>。fixtures/armor.csv 每列為精煉、防具等級、DEF 十倍值、RES。以原版核對所有 63 列。最小 v2 JSON 搭配原版 PNG 寫入器及空白封面產生測試檔。套裝 2000005198 對照關閉與啟用「突破規矩」時龍捲風暴加成空陣列與 [84]。完整角色輸出、實際桌面 PNG 與各職業樣本仍待收集。

## 移植順序與驗收

1. 解析 Lua 為來源、條件、效果代碼、目標、單位與數值運算樹。裝備含套裝、精煉、階級、卡片及附魔。技能依職業樹驗證等級、增益及觸發。敵人依 ID 載入屬性、種族、體型與抗性。未知語法保留位置並回報。
2. 依來源聚合效果，逐段比較素質、攻速、詠唱、乘區與傷害。逐公式固定 Python 負數整除、截斷、round 位數與運算順序。RRF 解析與傷害統計另建模組。
3. 分開實作 v3 讀寫及舊版轉接。驗收 JSON 和 PNG 雙向往返、重名、缺漏、損毀及未來版本拒讀，並重放 Web 契約。
4. **桌面採 Tauri 2**。WebView 處理操作與顯示，透過 typed invoke 呼叫薄層 commands，傳入版本化資料與 ID，回傳結果或欄位錯誤。Rust 核心獨立於 Tauri。中文標籤由集中語系表依 ID 或公式代碼取得。沿用桌面操作流程，逐項驗收配裝、技能觸發、比較、圖片專案與重播。使用單一前端。
5. 每個模組接入差分測試後才替換。Windows Actions 檢查 fmt、Clippy、測試、release 編譯及測試產物。UI 接入後增建 Tauri 安裝包測試。徵集匿名職業 JSON 時記錄版本、區服、職業、技能、目標與開關，逐欄比較相同資料下的 Python 與 Rust 輸出，差異須可追溯到公式及案例。
