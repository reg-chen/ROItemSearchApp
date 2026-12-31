# Independent Core tools

The query services are under `src/core/tools` and do not evaluate damage or mutate a V3 project.
The replay domain is also under `core/tools/replay`; existing `core::replay` and crate-level
`replay` paths are re-exported for compatibility. Raw replay decoding remains in
`core/io/rrf`. The data-only lookup table reader is in `core/io/query_tables.rs` and
never evaluates Lua.

## Lookup host contract

Load one `Catalog::load(data_dir)` and reuse it across list/detail requests. It reads the
actual client data; no copied full data tables, generated gameplay formulas, or Python runtime.
The same `NameIndex` used by legacy compatibility resolves display labels. Item IDs remain
the identity where known; unresolved DB names are explicitly namespaced `db:`, and a
non-unique resource name cannot authorize an apply operation. Lapine box keys retain the
original stable internal key, not its localized title. The existing migration enchant index
uses the same parsed records, retaining the occurrence-level positive evidence used before.

- `targets(kind, query, show_all)` => list of `{id,label}`.
- `routes(kind,target,show_all)` => list of `{id,label,groupId,groupLabel}`.
  Enchant group is numeric table ID; route ID is table ID + physical slot. Lapine show-all
  affects both targets and routes. Reform routes use numeric Reform ID.
- `detail(kind,target,route)` => title, summary, rows, materials, resetMaterials,
  description, canRandom/canEditProbability/canReload, probabilityKey. Row IDs
  identify a row in this catalog snapshot; itemId and slotId identify actual equipment
  outputs where available. Row-specific material records are retained. No hidden
  mutation: `enchant_output` resolves a selected row to the official item ID and
  physical slot; the eventual project host must explicitly apply and validate that action.
- `enchant::candidates/pick` mirrors random-upgrade priority and grade duplicate
  weights; caller provides a uniform integer roll. `lapine::roll` mirrors independent
  groups, missing probability mass, weights over 100%, exact value choices and display/
  effect templates; caller provides uniform unit samples.
- `lapine::ProbabilityStore::read/encode` supports the original V2 store and preserves
  unknown fields. The profile owner for reform is the **control item ID**
  `REFORM_TAB_ITEM::<id>`, not the input or output equipment. The native host implements
  profile editor persistence/reload and scoped project write-back. The query
  services stay independent of those desktop responsibilities.

## Differential verification

Run from `rust/` with the frozen baseline Python data and functions unchanged:
```sh
cargo run --locked --release --example query_tools -- ../data > /tmp/query-tools.json
python query_tools_reference.py .. /tmp/query-tools.json
cargo test --locked --test query_tools --test replay_viewer --test rrf --test rrf_analytics --lib
```
The reference script invokes the actual frozen pure parser functions (AST extraction of
only the functions involved avoids importing Qt), compares all records, and checks the
actual source when the old regex dropped valid data. Frozen baseline:
`699d06cb35eac5f1b1651f56493b8877d01a3273`.

Verified 199 enchant tables / 25,539 original entries with 78 additional client-defined
Zeny-only calls the original Python regex excluded; 207 Lapine boxes, all 254 display
and 203 effect templates; 1,437 reforms, including 16 records with bracketed material
keys omitted by Python; 43 rune stones with all original activation/rune/upgrade lists.
Three enchant table IDs occur twice (160/161/162): final metadata and accumulated slot
rows follow frozen Python. The non-standard three-field BF_Att_Box_TW target row has no
documented pair layout; it remains excluded as in the original, rather than falsely
treating its value 1 as an item ID. These are data-query parity checks, not proof that
all game's rules are represented by the client tables.

The native tools and replay viewer are connected to these services. The updater
and some optional replay viewer integrations remain unimplemented; actual Windows
visual and lifecycle acceptance is separate from portable UI/host tests.

## 物品與寵物查詢

物品查詢獨立於當前裝備部位、角色配裝與計算。採 Core iteminfo 全物品索引，支援 ID、名稱、說明、類別及分頁，並保留原始富文字說明。已確認的附魔結果、升階前後道具、改造結果、材料、符文啟用與強化材料，以及寵物認養／進化關聯，一律經過共用的真實 Item ID 連結開啟該物品查詢視窗。

「相關事項」由已載入的官方查詢 Catalog 及寵物關聯生成唯讀反向索引，按 Item ID 取得合法目標及路線，再以原生 IPC 驗證後開啟對應的獨立工具（不具配裝修改權限）。共用材料與大量裝備路線採分組索引而非物化所有組合；結果分頁、輸入長度及索引容量有上限，無法產生索引時只阻擋相關事項，不影響原查詢或 Core 計算。無真實 ID 的歧義項不建立關聯。外部資料庫連結只有使用者點擊時開啟，查詢和反向索引本身完全離線。任務資料與全站掉落反向索引不在這個版本範圍；單怪物掉落物採按需查詢。

寵物資料來源及更新方式見 [UPDATER.md](UPDATER.md)。

物品查詢主分類為裝備、服飾、影子、卡片、附魔、寵物、消耗品與其他。裝備再分武器／防具，依官方部位及已解析武器類型細分；卡片按官方適用部位，服飾／影子按其實際部位。頭部區分單一部位及上中、中下、上下、上中下；飾品區分專屬左、專屬右、左右皆可。頭具通用卡片是適用範圍而非同時佔用三槽。這些查詢分類以既有部位集合判斷，並不新增裝備槽或影響配裝合法性。先過濾完整資料，再分頁；不因缺少效果程式或職業限制而隱藏可查詢的物品。消耗品沒有完整官方型別表，僅採明確的官方使用／恢復劑說明與已知組合料理 ID，尚無證據的仍屬其他。寵物兌換券不視為寵物蛋；保留一般物品查詢。官方物品說明直接顯示；寵物關聯的來源紀錄保留在資料與維護文件，不在查詢版面重複顯示。

### 單怪物掉落物

怪物查詢視窗的「取得掉落物」只讀選定 Monster ID 的本機快取或既有 `data/monster/<ID>.json`；若沒有相關欄位才向目前偏好設定的 API 發出一次請求。刷新需要使用者操作，與一般怪物查詢共用原生金鑰、每秒限制及 429 backoff，不掃描 ID、不背景下載，也不將 API 結果加入 Git 或發行套件。結果依 **普通／MVP／地圖限定** 分別保留實際 Item ID、數量及來源提供的機率；沒有資料顯示未知，已知空列表與未提供列表區分。物品名稱優先使用本機官方 Catalog，點擊開啟物品查詢視窗；來源按鈕可開啟對應資料庫頁面。

- Divine Pride：[API 文件](https://divine-pride.net/tools/api-doc)，`probability` 為小數比例（以 [22155 的 Deep Earth Energy](https://www.divine-pride.net/database/monster/22155) 0.05 → 5% 對照）。本機既有 JSON 含 `drops`、`mvpDrops`、`mapSpecificDrops`；缺失機率不視為 0。
- RagnaPlace：[公開 API](https://ragnaplace.com/en/api)、[OpenAPI](https://api.ragnaplace.com/v1/openapi.json) 的 `MobDrop`，`chance` 單位為萬分之一，`item.id`、`map.id` 為明確引用。使用者金鑰留在原生宿主，快取延續原本 24 小時策略，顯示 RagnaPlace 及回連。
- 原生快取與官方資料、專案分離，寫入前驗證怪物 ID／台服區域、欄位、長度及機率；不保存原始 API URL、憑證或整份回應。一般怪物統計資料存檔時，不丟失原有掉落資訊。缺漏的欄位、區域不符或網路失敗都不覆寫有效快取。

### NPC 附魔補充與手動洞位搜尋

客戶端 `data/EnchantList.lua` 為第一優先，原檔與既有規則不覆寫。
`rust/data/json/npc_enchants.json` 是獨立的缺表補充：以真實裝備 ID、附魔結果 ID、
實體洞位（0 開始）及來源網址記錄。現有官方表有對應宿主時整筆略過補充，
即使舊官方代碼有歧義也不使用 NPC 補充覆蓋。補充表的 ID 保留 90000001 起，
與遊戲物品 ID 不混用。只顯示有證據的可用結果，沒有完整機率及材料規則
就不開啟隨機或升級模擬；不把詞綴表當作洞位附魔。

本輪補充戰死者之墓頭具（14）、超時空頭冠（19）、戰魂頭盔（19）、
時光超越者之靴（1）、七王家奉承／惡言外袍（2），共 55 件。
來源見各表內的 `sources`、`evidence`；超時空頭冠舊公告詳細表無法讀取，
其洞位細節另以兩份台服玩家紀錄交叉核對，不宣稱全由官方頁面直接取得。
以[官方附魔指南](https://ro.gnjoy.com.tw/Notice/Guide_View?id=216543)進行全站
連結與本機物品 ID 的交集盤點；幻影系列、EDDA 生體、幻象／全自動、
施密特及其餘七王家外袍仍有舊公告無法取得逐洞證據或表格不完整的情形，
保留未確認缺漏，不套用相似裝備表。官方詞綴指南只作缺漏盤點；
既有 `data/lapine_random_options.json` 原值不修改。

手動 N 洞查詢使用 `attachmentPartBrowse`：由 Core 的實際卡槽數決定
查詢類別（洞位序號小於卡槽數只列卡片，其他位置只列附魔；未選裝備不猜測）。
卡片按適用部位，附魔以同一個 ID 的所有已知適用部位集合搜尋（一般頭上／中／下
同類；服飾、影子分開），不在同類別內因宿主或洞次縮限瀏覽清單。部位集合由同一份合法性 Catalog 的宿主／洞位
關係反查，不複製手動標籤資料。正常套用仍驗證選中宿主、洞位等完整資格；
強制模式依既定 Core 契約。裝備旁「附魔」按鈕仍使用精確的宿主與洞位表，
不把手動瀏覽清單視為官方可附魔清單。物品查詢工具和計算共用相同補充解析。

詞綴工具保留完整 Lapine 原始 207 筆資料，以版本化 `lapine_refine_tools.json`
記錄由原始道具說明核對的 45 個純精煉道具 ID（含精煉箱、券、鎚及純精煉強化箱）。
詞綴目標／路線、裝備旁按鈕以及相關事項反查共用此分類；「顯示全部」也不列純精煉道具。
不修改原始 LUB 或既有機率表，不依英文代碼含 Refine 或中文名稱猜測是否有詞綴。
真正的詞綴改造裝置，即使尚無機率表，仍保留可查詢。

NPC 補充輸出以共用穩定 ID 解析器驗證：Host 的直接選取、隨機候選來源、
主視窗及查詢工具一致，仍要求原始 occurrence 精確符合裝備與洞位；Listed 表不能隨機抽取。
回歸包含所有 55 件補充宿主的 Host 套用路徑及實際可執行的結果，不僅比對清單。
