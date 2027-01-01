# Rust 版資料更新（Updater）技術說明

本文件供原作者實作新版 updater，列出原版與 Rust 版的資料檔案對照、目前實際載入方式及更新相依性。比對基準為原版凍結 commit `699d06cb35eac5f1b1651f56493b8877d01a3273` 與本重構最終資料配置（正式 ruleset schema v1）。

**原版根目錄 `data/` 共 87 個檔案，84 個未變更、3 個修改，無刪除或新增。** `data/monsters.json` 只新增名稱索引「被侵蝕的坦」ID 22371；`data/USER_AttackTriggers.lua` 與 `data/USER_SkillTriggers.lua` 保留原作者表結構與效果語法，補入穩定 RuleId／BuffId；其餘官方及原有資料維持原始位元組。原版裝備覆寫直接使用 `data/USER_EquipmentProperties.lua`，不再複製維護。凍結來源仍以原始 commit 為準，不改測試 oracle。原生 updater 已實作；測試階段使用 rust-baseline 資料來源，正式 release 由維護者另行設定。

## 1. 實際目錄對照

| 資料種類 | 原始碼儲存庫位置 | Windows 可攜版安裝位置 |
| --- | --- | --- |
| 原始官方及補充資料 | `data/<filename>` | `<EXE 所在目錄>/data/<filename>` |
| 離線怪物快照 | `data/monster/<ID>.json` | `data/monster/<ID>.json` |
| Rust 規則 JSON | `rust/data/json/*.json` | `data/ruleset/json/*.json` |
| 作者原有自訂 Lua | `data/USER_EquipmentProperties.lua`、`data/USER_AttackTriggers.lua`、`data/USER_SkillTriggers.lua` | `data/ruleset/lua/custom/USER_*.lua`（打包映射，唯一維護源） |
| 技能 Buff 資料 | `rust/data/lua/custom/skill_buffs.lua` | `data/ruleset/lua/custom/skill_buffs.lua` |
| 發行資料雜湊清單 | 打包階段產生 | EXE 同層 `DATA-SHA256.txt` |
| 選用技能圖示 | 不納入 Git | `data/skill-icons/<SkillID>.png`（使用者自行提供） |

注意：官方 Lua 不另複製至 `rust/data/lua/official/`；`rulesets.json` 的 `original_client_sources.runtime_path` 為來源記錄的邏輯路徑，**並不是目前可攜版的實體位置**。應以 [official-inputs.txt](data/official-inputs.txt) 與 [stage-portable.py](desktop/scripts/stage-portable.py) 的實際打包路徑為準。manifest 的 25 筆 `original_client_sources` 是來源證據清單，並非 27 個正式輸入的等價清單；例如技能表版型與 EFST 來源僅供證據，而部分補充 JSON 及 CSV 為實際輸入。

## 2. 有差異的檔案：原始資料與目前實作

下表檔名皆以 `rust/data/json/` 為前綴；發行時一律對應 `data/ruleset/json/`。原始檔案欄列出原版資料／程式實際定義或其依據。新增的補充證據不是原版既有的獨立資料檔。

| 新版檔案 | 原版檔案及資料來源 | 目前實作／更新注意事項 |
| --- | --- | --- |
| `pet_relations.json` | 原版無獨立關聯表；本機寵物蛋 iteminfo 與經核對的補充關聯 | 129 組唯讀寵物關聯，明確 ID 連結認養、飼料、飾品、進化；不執行效果，不影響穿戴。來源與未確認 ID 詳見下方寵物段。 |
| `buff_entries.json` | `data/all_skill_entries.py` 的料理及常駐效果、自訂 NPC 等 | 61 筆原版非技能條目及 13 筆自訂非技能條目；組合料理、互斥群組與職業移速仍在此。技能條目已獨立為 Lua，IO 依原順序合併至同一 Buff Catalog。 |
| `jobs.json` | `data/job_dict.py` 的 `job_dict`，欄位 `TJobMaxPoint` 與 `GetPureJob` | 職業 ID、職業素質補正、職業繼承／裝備職業判斷；不再於正式程式匯入 Python。 |
| `job_status.json` | `data/job_dict.py` 的 `job_4th_hpsp`、`WPASPDdata`；`ro_core.py:stage20_load_job_status_tables` | 按職業保存 HP、SP 等級序列及武器 ASPD 表。來源缺值仍保留，不自行補數。 |
| `legacy_job_names.json` | `data/job_dict.py` 的 `job_dict[*].name` | 舊版中文職業名稱與 Job ID 對照，僅供顯示／舊檔轉譯。 |
| `roc_job_codes.json` | `data/job_dict.py` 的 `job_dict[*].id`；原版 `ItemSearchApp.py` 的 `add_effects_from_variables` | 職業 ID 至 ROC 外部代碼的資料表；ROC 的效果投影與匯出程式已移入 Rust Core IO。`data/default.txt` 為同一份作者 ROC 模板，加入正式輸入與可攜包，由 RuntimeCatalog 一次驗證、解析；缺漏或格式錯誤只停用 ROC 匯出。 |
| `damage_job_prefixes.json` | `data/job_dict.py` 的 `job_dict[*].selectskill` | 依 Job ID、技能代碼前綴篩選原版傷害技能清單；目前 Desktop Host `damage_choices.rs` 以 `include_bytes!` 內嵌此表，外部 manifest 亦列出該檔，但單獨換 JSON **不會改變 UI 的選擇邏輯**。現階段改動此表須重編 EXE 並同步 manifest；若要獨立更新，可讓 Host 改由同一規則快照讀取。 |
| `combat_tables.json` | `ro_core.py` 的 `STAGE17_DAMAGE_TABLES`、`STAGE17_WEAPON_TYPE_SIZE_PENALTY`、`_stage17_weapon_refine` 及相關武器／技能增傷對照 | 屬性相剋（依等級）、物理武器體型修正、DEX 武器類別、精煉／超精煉浮動及部分技能專屬增傷對照；共用 Core 計算，支援版本化資料表，公式本身仍在 Rust 領域模組。 |
| `skill_tree_profile.json` | `data/skill_tree.yml`、`data/skilltreeview.lub`、`data/SkillInfoList.lub`、`data/SkillDescript.lub`、`data/skillneme.csv`、`data/job_dict.py`、`data/iteminfo_new.lua`、`skill_client_data.py` 與 `ro_core.py` | 職業階段、技能點數、最高等級、前置、任務／額外技能、技能排列與獨立／外部觀測來源；各來源雜湊記錄在檔內。改版新增技能 ID、轉職、前置或最高等級時，同時更新 CSV、相關原始資料與此 profile；不以舊中文名稱推測新 ID。 |
| `placement_profiles.json` | `data/equipment_slot_rules.json`、`equipment_slot_rules.py`、`data/job_dict.py`、`data/iteminfo_new.lua` 和原版部位／職業邏輯；另有來源核對補充 | 位置 ID、職業家族及別名、武器雙持／雙手限制、可精煉飾品、明確可升階武器、缺表但有正面證據的補充附魔路線和服飾附魔部位。補充路線使用實際物品 ID，官方 EnchantList 同一裝備／附魔 ID 若已具有路線，則以官方格位為優先；不得捏造機率、材料或未確認部位。原始 `equipment_slot_rules.json` 仍直接讀取；profile 和官方來源共同建立合法性檢核，不能只更新其中一份便認定合法性已完整。 |
| `legacy_confirmed_attachments.json` | 原版匿名存檔、RRF 觀測、`data/iteminfo_new.lua`、`data/EquipmentProperties.lua`、`data/ItemDBNameTbl.lua`；新增人工確認與來源佐證 | 舊版相容層限定於部位、孔位、主裝備與附件 ID 的轉譯／保留證據，含純外觀及既有 V3 歷史附件證據；同名服飾石改用共通資料辨識，已不需待確認清單，無法使用的殘留投射物改由正式職業及物品類型檢核。不等於一般官方附魔合法性；新增資料必須有來源或確認，且重新驗證現行程式。詳見 [LEGACY_SOURCE_EVIDENCE.md](LEGACY_SOURCE_EVIDENCE.md)。 |
| `monster_aliases.json` | `ro_core.py:stage18_parse_monster_payload` 的 element／size／race／class aliases | Divine Pride／離線怪物資料的名稱正規化。Core 及獨立解析器共用內嵌表；目前外部 manifest 資源若與 EXE 內嵌表不同，啟動會拒絕。此檔變動須同步發布新 EXE。 |
| `rulesets.json` | 原版無對應檔；由 [prepare_data_profiles.py](prepare_data_profiles.py) 建立來源及 SHA-256 登錄資料 | 規則集版本、region、revision、default_ruleset_id、22 個 JSON Catalog、4 份自訂 Lua（schema v1） 及來源雜湊。上述任何受檢核資產的實際位元組變更，都必須更新相符 manifest。 |

另外有以下獨立檔案：

| 新版檔案 | 原版來源 | 目前實作 |
| --- | --- | --- |
| `data/USER_EquipmentProperties.lua` | 同一份原作者檔案 | 28 筆自訂裝備資料，原始 Item／Type／Stat／Combiitem／OnStartEquip 語法；官方同 ID 以自訂覆寫，絕不重複套用。 |
| `data/USER_AttackTriggers.lua` | 同一份原作者檔案 | 304 個物品、346 條攻擊觸發；維持原始 Item ID 索引、`OnTrigger = function() ... end`、機率、條件、持續時間；新增穩定 RuleId。 |
| `data/USER_SkillTriggers.lua` | 同一份原作者檔案、`skillneme.csv` | 140 個 Buff 綁定、83 條技能觸發；原 Skills 代碼載入時精確解析為 Skill ID，保留 RuleId、Refine／Grade／Sum／Partners 等欄位。 |
| `rust/data/lua/custom/skill_buffs.lua` | `data/all_skill_entries.py`、`USER_SkillTriggers.lua` | 144 筆原版技能及 8 筆自訂技能，原始效果語句與所有穩定 ID 保留；被動技能仍由官方 `data/skillbuff.lua` 讀取。 |
| `rust/data/binary/rrf_cp950.bin`、`rrf_big5.bin` | Python 的 CP950／Big5 codecs，原版 RRF 讀取流程 | [rrf_name_tables.py](rrf_name_tables.py) 生成的固定轉碼表，Rust 於編譯期內嵌；不需隨可攜版單獨散佈。改動需重編 EXE。 |
| `rust/data/official-inputs.txt` | 原版沒有獨立的正式載入清單 | 27 個原始資料檔的允許清單，打包及 Core SourceSnapshot 共用。此清單編譯期內嵌；新增／移除正式來源時須配合程式及打包更新。 |

## 3. 原版仍被直接讀取的檔案（格式保留）

目前的 27 個正式原始檔案以 [official-inputs.txt](data/official-inputs.txt) 為唯一完整清單（包含 `default.txt`），不再於 MD 複製檔名。打包使用同一清單複製到 EXE 同層 `data/`，另包含原有 45 份 `monster/<ID>.json`。新增來源須同步修改載入、打包及版本清單。

重要：`USER_iteminfo_new.lua` 仍直接讀取（不是將所有 USER 檔案一律轉 JSON）；與 `iteminfo_new.lua`、`EquipmentProperties.lua` 及新版自訂覆寫共同組成物品及效果 Catalog。
原始 `skillneme.csv` 仍直接讀取技能規則、公式與 ID；使用者自訂公式由獨立 overlay 保存，不應直接覆寫官方 CSV。

## 4. 原版已保留於 Git，但目前不列入可攜版原始資料清單

下列 12 個檔案與原版完全相同，並非從儲存庫刪除；新版 updater 不需盲目複製整個原版資料夾。三份 `USER_*.lua` 改為規則集來源，見第 2 節，並非停用。

| 原版 `data/` 檔案 | 現行替代或用途 |
| --- | --- |
| `all_skill_entries.py` | 技能對應 `lua/custom/skill_buffs.lua`，料理等靜態資料對應 `json/buff_entries.json`。 |
| `job_dict.py` | 拆為職業、HP/SP/ASPD、舊名稱、ROC 及傷害技能前綴資料；技能樹資料亦依此來源生成。 |
| `skill_tree.yml`、`skilltreeview.lub` | 技能樹 profile 來源；新版本改動時應重新產生 profile，不是直接放進目前可攜版即可生效。 |
| `EFSTIDs.lua`、`stateiconinfo.lua` | 官方狀態名稱／NPC Buff 等規則的來源證據，目前不直接打包；如要新增由此直接載入的功能須新增正式來源。 |
| `KRO_equipmentproperties.lua`、`KRO_itemInfo_true.lua` | 其他版本的原始資料；目前 TWRO 正式載入清單未使用，不假設混用安全。 |
| `packageitem.lua` | 原始來源保留，目前未列入可攜版正式載入清單。 |
| `default.json` | 原版空白專案模板；Rust 使用型別化 V3 Build／預設建立流程。 |
| `__init__.py` | Python package 檔，不是 Rust runtime 資料。 |
| `version.txt` | 舊版版號檔，未列入現行可攜版清單；新版 updater 應從可信的更新版本 manifest 辨識程式與資料版本。 |

## 5. Updater 與版本相依契約

### 現行行為（已實作）

- `LoadedData::load_portable` 讀取 EXE 旁 `data/`，要求配套的 `data/ruleset/`；載入者自行選擇舊資料資料夾時，可以使用內嵌規則作相容預設。
- `RulesetAssets::load` 讀取 `json/rulesets.json`，以 default_ruleset_id 選定一份 profile，檢核相符 JSON 與 custom Lua 的 SHA-256、檔名、regular file、路徑及大小。部分更新或錯誤雜湊應明確失敗，而非放寬檢核。
- `SourceSnapshot::capture` 使用固定原始資料清單，將檔案擷取為不可變 bytes 並生成指紋，讀取期間有變動則拒絕。但現行 loader **不以 rulesets.json 中 original_client_sources 的 SHA-256 逐檔強制比對原始資料**；那些欄位目前屬來源證據，`DATA-SHA256.txt` 亦為打包階段產物。
- 一般外部規則表更新後關閉並重新啟動程式，即可載入新快照。但 `damage_job_prefixes.json` 在 Host 內嵌；`monster_aliases.json` 明確要求與內嵌表相符；RRF 二進位轉碼表與正式資料清單也為編譯期資產。這四類不能視為可獨立熱更新，修改時須發布相容 EXE，或先將對應程式改為共享外部快照。
- 原始程式更新中的 `update.py`、`git_data_updates.py` 仍在 repo 供參照，已接線的 Rust 原生 updater 不依賴這兩個 Python 腳本，僅保留原版參照。

### 現行更新設計及發布契約

1. 分別辨識 EXE 版本與資料／規則集版本，透過可信上游發行資料取得相容版本、完整檔案清單及雜湊；不可將 manifest 內部 SHA-256 當成發行來源認證。
2. 以下資料應視為同一相容更新集合：官方原始資料、衍生 JSON、自訂 Lua、規則集 manifest 與發行雜湊。可只下載有變動的元件，但必須組成完整且版本一致的候選資料快照。
3. 更新先下載至暫存，驗證發行包完整性、路徑、安全性及雜湊，再以相同 Core 建立候選 Catalog；未知 schema、缺來源、無法執行、部分修改均應報錯。若僅資料更新，不需重新下載相同 EXE。
4. 關閉正式計算程序後整批替換，保留原版本供回復；不可在既有資料快照擷取期間逐筆覆寫。以候選程式及完整資料離線驗證後才進入替換；替換、校驗及程序啟動失敗回復原版。Windows 實際 UI 啟動及更新復原仍需實機驗收。
5. 保留使用者專案、單裝備預設、偏好設定、歷史、自訂公式／自訂附魔設定、以及選用技能圖示等，不隨官方資料版本替換。避免刪除任何不在 updater 管理清單內的檔案。
6. 原版 Python 基準與固定測試 oracle 不變。資料更新與 Rust 版規則的生成應使用獨立正式版本流程，而不是對凍結來源直接覆寫；有新伺服器／更新資料時可建立獨立規則集版本。未實作的來源不得直接假定為零。

## 6. 開發與維護進入點

- [prepare_data_profiles.py](prepare_data_profiles.py)：只驗證凍結轉譯參考（`rust/fixtures/migrated_catalogs/`）及更新／驗證 runtime manifest 雜湊；不會覆寫作者維護的 Lua 或 JSON。正式 updater 不要求安裝 Python。
- [skill_tree_profile.py](skill_tree_profile.py)：以固定技能參考資料和來源雜湊生成技能樹 profile。新版技能變動應以明確版本的來源重新產生並驗證。
- [stat_reference.py](stat_reference.py)、[status_reference.py](status_reference.py)、[generate_roc_reference.py](generate_roc_reference.py)：對照原版 Job 補正、HP/SP/ASPD 及 ROC 職業碼。
- [stage-portable.py](desktop/scripts/stage-portable.py)：實際可攜版資料清單、位置、打包時雜湊及 `DATA-SHA256.txt` 的生成。
- [rulesets.rs](src/core/io/rulesets.rs)、[source_snapshot.rs](src/core/io/source_snapshot.rs)、[runtime_catalog/loading.rs](src/core/io/runtime_catalog/loading.rs)、[runtime_catalog/assembly.rs](src/core/io/runtime_catalog/assembly.rs)：載入契約與 Catalog 組裝；[startup.rs](desktop/host-core/src/startup.rs) 為桌面共用載入入口。
- 新增資料版本時應保持 [VALIDATION.md](VALIDATION.md) 中的凍結參考、既有回歸及完整性檢查；不能用替換預期結果讓差分通過。

更新器應直接共用 Core 的載入與驗證能力，UI 不另外實作資料合法性或計算規則。

### NPC 附魔缺表補充

`npc_enchants.json` 為獨立版本化補充，納入原 ruleset SHA-256 manifest；僅在原始 `EnchantList.lua` 尚無該宿主時使用。維護時採穩定物品 ID、實體洞位及來源證據，不更動原 Lua/JSON 資料；既有來源優先。細節與證據限制見 [技術總覽的查詢工具](TECHNICAL_OVERVIEW.md#查詢工具)。


已補充戰死者之墓頭具（14）、超時空頭冠（19）、戰魂頭盔（19）、
時光超越者之靴（1）、七王家奉承／惡言外袍（2），共 55 件。
來源見各表內的 `sources`、`evidence`；超時空頭冠舊公告詳細表無法讀取，
其洞位細節另以兩份台服玩家紀錄交叉核對，不宣稱全由官方頁面直接取得。
以[官方附魔指南](https://ro.gnjoy.com.tw/Notice/Guide_View?id=216543)進行全站
連結與本機物品 ID 的交集盤點；幻影系列、EDDA 生體、幻象／全自動、
施密特及其餘七王家外袍仍有舊公告無法取得逐洞證據或表格不完整的情形，
保留未確認缺漏，不套用相似裝備表。官方詞綴指南只作缺漏盤點；
既有 `data/lapine_random_options.json` 原值不修改。

純精煉 Lapine 道具另以 `lapine_refine_tools.json` 記錄 45 個穩定控制道具 ID，納入同一 manifest。原始 207 筆 Lapine 資料保留；分類不以名字猜測，真正詞綴器即使缺機率資料仍可查詢。
這是查詢用途分類，不刪除官方 Lapine 表或既有詞綴機率資料；更新時應依原始道具效果證據維護，不靠顯示名稱比對。

### 料理組合與來源修正

`buff_entries.json` 仍維持原有穩定狀態識別。官方來源補正六項基本素質、魔幻香水、極限藥水及戰神蒂爾之祝福的缺漏，另包含 `selection_presets`（道具 ID、組合狀態 ID、持續時間及未模擬的恢復／移速資料）。更新時保留原有狀態 ID，不可將道具組合另生成重複的效果程式。詳見 [VALIDATION.md](VALIDATION.md) 料理資料修正段。

### 移動速度、命中、暴擊及技能規則

五份規則已移至 `rust/data/json/` 並納入同一正式 manifest，更新時保留來源證據，重新檢核後重啟即可使用，不需重編 EXE：

| 檔案 | 用途 |
| --- | --- |
| `movement_rules.json` | TWRO RRF 實測與使用者確認的移動延遲、裝備與姿態規則 |
| `physical_hit_rules.json` | 物理命中率規則及缺漏標記 |
| `skill_critical_rules.json` | 技能暴擊規則、來源證據與未確認條件 |
| `skill_rule_corrections.json` | 經驗證的技能規則修正 |
| `skill_rule_supplements.json` | 原作者缺漏技能的補全與來源限制 |
| `replay_noncombat_statuses.json` | 已審查的純視覺／非戰鬥 EFST；不影響裝備本體效果 |

上述資料不是官方 LUB 檔案，也不由 `prepare_data_profiles.py` 重新推導。維護者可調整適用欄位並以 `python rust/prepare_data_profiles.py --source <凍結來源 checkout>` 更新同一份 ruleset manifest；Core 公式與輸入 schema 不變。對於原作者有實測的計算公式，不以外部計算機的數值任意取代。

移速消耗道具、定級／習得技能與詠唱狀態仍共用 `buff_entries.json`／`skill_buffs.lua`，職業被動由 `job_movement` 提供，不再另外維護 NPC／移速道具獨立檔案。

## 自訂 Lua 維護規則（正式 schema v1）

- 裝備覆寫直接維護 `data/USER_EquipmentProperties.lua`；沿用 `Item`、`Type`、`Stat`、`Combiitem` 與 `OnStartEquip = function() ... end`，例如 `if GetRefineLevel(4) >= 12 then ... end`。
- 攻擊觸發直接維護 `data/USER_AttackTriggers.lua`，保留 `UserAttackTriggers[ItemID]`、`OnTrigger` 函數式效果語法，新增唯一穩定 `RuleId`；觸發所需的裝備條件沿用 `Requires`（例如 `"2+3|4"` 表示同時裝備 2 與 3，或裝備 4）。`OnTrigger = function()` 獨立一行，外層 `end` 緊接規則表的閉合大括號；內部 if/end 及原註解保留。IO 解析效果語句後交給同一共用 Core，不執行任意 Lua。
- 技能觸發直接維護 `data/USER_SkillTriggers.lua`，`Triggers` 保留 `Skills`、`Seconds`、`Effects`、`Refine`、`Grade`、`Sum`、`Partners` 等欄位，只增添穩定 `RuleId`。技能代碼由 IO 解析為正式 Skill ID。

**穩定識別契約：** 新增或修改 Buff 綁定時，優先使用 `skill_buffs.lua` 中正式的 `BuffId`，保持原 Lua 字串 key／技能代碼陣列的語法，例如：

```lua
Bindings = {
    ["custom:30e490f107c251859a97a9502c6f79d0"] = {"SM_MAGNUM"}, -- 怒爆
}
```

舊的 `["怒爆"] = {"SM_MAGNUM"}` 仍可由 IO 對照唯一有效的歷史顯示名稱，但中文不是 Core 計算 key。若同一 Buff 同時有穩定 ID 和舊中文綁定，以穩定 ID 為準；ID 無效或未知、名稱有歧義皆明確拒絕，不猜測。改名稱、調整效果或說明時保留既有 `RuleId`／`BuffId`，新增規則才配置新的唯一 ID（`custom:<32 位十六進位字元>`，例如去掉連字號的 UUID v4）；不要以名稱 hash 取代已保存的 ID。

`Effects` 的 `{refine}`、`{weapon}`、`{above6}` 等仍由共用狀態提供。新資料必須通過型別、重複 ID、合法技能代碼、效果語法及 manifest 驗證。未發布的過渡規則包不做多版本相容；正式 ruleset 從 schema v1 起算。此版本不是完整專案 JSON 的 schema，原版 Python 存檔、PNG、RRF 相容流程不受影響。

發布時 manifest 登錄的 Lua、JSON 與 `rulesets.json` 使用同一份版本／雜湊清單，更新後重新啟動。原始 `USER_iteminfo_new.lua` 已使用官方格式，位置不變。測試版請解壓至全新程式目錄，不混裝先前開發版資料；保留個人配裝、設定及其他非發行資源。

凍結遷移的精確對照資料只供回歸，日常更新不需要重新產生凍結 oracle，更不能改寫原作者已驗證的基準結果。

### 寵物與物品關聯（唯讀查詢）

- 寵物蛋名稱、親密度效果及說明仍讀 `data/iteminfo_new.lua` / `USER_iteminfo_new.lua`；實際效果仍由既有 Core 裝備規則計算。
- `rust/data/json/pet_relations.json` 是額外的顯示用認養／餵食／飾品／進化關聯。以寵物蛋 Item ID 為主鍵，資料參考 [仙境全書・寵物資料](https://ro.ntome.com/pet)（2026-12-30），相關道具 ID 與本機 iteminfo 核對。未保存網頁效果描述、圖片或攻略全文。無法唯一確認的 ID 不納入反向索引：神木樹液果凍（兩筆未精確對應）、幸運珠鏈（2608/2626/2694 歧義）；熱騰騰的糕餅未唯一確認寵物蛋 ID。
- 本批資料含 129 組寵物關聯、445 筆已解析道具引用、3 筆待確認引用。寵物箱 9101/9113 由官方說明確認屬寵物蛋，僅補查詢分類，不更改穿戴合法性。
- 若未來要更新，可用人工提供的本機 HTML 執行開發工具 `python rust/pet_relations.py pet.html --output rust/data/json/pet_relations.json --date YYYY-MM-DD`；重新核對歧義與顯式名稱別名，更新 `rust/data/json/rulesets.json` 對應 SHA256。正式程式無須 Python 或網路。
- 物品查詢的「相關事項」由現有附魔、改造、附加能力、符文及寵物關聯資料自動建立反向索引，不另維護一份關聯表。對應工具以唯讀、明確 Item ID 和路線開啟。未確認資料不猜測；任務與全站反向掉落不納入。怪物掉落採單一怪物按需查詢及本機快取，不納入正式靜態反向索引。

### 命中、暴擊及技能補充資料

`data/SkillInfoList.lub` 已列入正式來源清單；Core 以官方 Skill ID 及等級取得 SP 消耗，缺少資料不阻擋既有傷害。命中、暴擊、技能修正與補全表為已納入外部 manifest 的資料，非由官方 LUB 直接取代。敵方 API 快照如有 AGI、FLEE 或原始 LUK，保留其選填欄位；不從歷史預設 LUK 推定已知暴擊門檻，也不將外部怪物的攻擊暴擊值當成目標所需 CRI。


### 怪物名稱索引及使用者快取

- `data/monsters.json` 唯一新版追加項為 ID 22371「被侵蝕的坦」。不需改原版欄位格式。其官方數值仍須來源快照或 API 回應。
- 完整的 Divine Pride 查詢可儲存選定資料根目錄下 `monster/<ID>.json`，存在時詢問覆蓋並驗證原檔。RagnaPlace 則使用獨立 24 小時快取，不將部分資料當成完整來源。保留原始 LUK、AGI、FLEE 等已知選填欄位。
- 掉落資料優先從已有本機 JSON 或依供應商分離的 AppData 快取取得；只有缺漏時的使用者明確查詢或確認更新才呼叫 API。無全站抓取、無需要大量 API 的反向索引。快取不是正式規則資料，不需要 updater 更新或散佈，不含 API 金鑰。

### 原生 updater（暫用 rust-baseline 資料來源）

- 程式預設不連線；僅開啟更新工具或使用者勾選「啟動時自動檢查主程式更新」才檢查。啟動檢查只報告主程式有更新，不自動下載、關閉或安裝。
- 發行時以同一份 `data/ruleset/json/rulesets.json` 的選填 `updater` 區段設定 GitHub repository、release tag、platform、依序排列的 HTTPS sources 及受管檔案尺寸與雜湊。未設定即停用；測試期間 `repository: reg-chen/ROItemSearchApp`、`branch: refactor/rust-baseline`，使用該分支的對應資料路徑；正式 release 尚未指定。
- 已安裝 manifest 的 repository 為信任起點。暫用分支模式先由 GitHub Git ref API 解析 branch 為固定 commit，再讀取該 commit 的 rulesets.json，依其 SHA256 清單同步資料；所有 raw 來源固定同一 commit。分支來源不允許 EXE。正式主程式的 GitHub latest stable release metadata 提供獨立 `rulesets.json` asset 的 SHA256，取得並驗證後才接受其有序 mirrors（portable、repository）及檔案資料。既有規則集雜湊優先，禁止衝突；線上失敗維持本機資料，不混合未驗證資料。
- 經同一個 native HTTPS stream 切塊下載（1 MiB Range，支援伺服器不提供 Range 的完整回應），逐檔驗證範圍、尺寸與最終 SHA256；失敗時清除該檔暫存並按 manifest 順序試下一個來源。候選位於安裝資料夾同磁碟 `.ro-update/stage-…`，以正式 Core loader 驗證完整資料。如果同時更新主程式，由已驗證的新程式離線載入候選資料再確認。

- 原生 launcher 將現行主程式複製成同磁碟的獨立暫存 helper，核對內容後以早期命令模式執行（不經 renderer 傳入路徑、指令或 PID），使用父程序建立的私有 stdin/stdout pipes；沒有常駐 listener、TCP 埠或對外 HTTP。
- helper 在已驗證候選、取得原主程式確切的 OS process handle 後才寫入 `RO_UPDATE_READY_V1\n`。主程式等待最多 30 秒；格式錯誤、中斷、逾時停止 owned helper，不強制終止主程式。
- Tauri `request_verified_shutdown` 走既有主視窗正常關閉事件，透過更新 ID 將該次確認與既有工作空間原子保存流程關聯。取消、busy、未完成 recovery、保存失敗、過期或視窗關閉失敗皆不授權替換。偏好設定可勾選「更新時自動暫存並關閉」，預設關閉；只略過已確認的 native updater 關閉詢問，普通關閉仍按原流程。
- 只有成功保存且收到原生主視窗 Destroyed 事件後，主程式才透過私有 pipe 發出 `RO_UPDATE_ACCEPTED_V1\n`；其他情況為 `RO_UPDATE_DECLINED_V1\n` 或 EOF。helper 必須等待同一個 OS process handle 確實終止，並且具有明確期限，才可以替換 EXE。單憑 PID、EOF、renderer callback 或逾時都不足以授權更新。完成關閉後，helper 以 journal 記錄逐檔替換與備份、重新檢查已安裝 SHA256，再啟動主程式。任何替換失敗回復原檔；下次啟動離線處理未完成 journal，清理已完成、取消的暫存及超過 48 小時的未完成暫存。受管舊檔僅在 manifest 已移除且本機雜湊仍等於舊值時移除；使用者專案、一般偏好、技能圖示不在受管清單。

更新清單的原生 `UpdateSelection` 接受已驗證規則集／發行來源衍生的階層計畫，不另外維護檔名或雜湊。變更、缺少的檔案預勾，未變更唯讀；一般群組為三態 checkbox，必須同版本生效的群組整組選／取消。UI `updateSelectionView` 只顯示原生 tree 並傳回選取 ID，正式套用前仍重新驗證選取與完整候選。偏好另保存「啟動時自動檢查主程式更新」（預設不勾），與自動暫存關閉互相獨立；不因選項而自行啟用網路來源。

發布流程（來源經作者確認後才執行）：先用現有 portable staging 流程取得完整目錄與 exe，再使用 `python rust/desktop/scripts/prepare-update-release.py <portable> <asset-dir>/rulesets.json --repo <owner/repo> --tag <tag> --source 'portable=https://<host>/{tag}/' --source 'repository=https://raw.githubusercontent.com/<owner/repo>/{tag}/'`。依需要額外加入 NAS 等 HTTPS mirror；順序即 fallback 順序。工具產生與 portable 內完全相同的獨立 manifest asset，更新既有 DATA-SHA256，並不發布或寫回來源 checkout。將 manifest asset、主程式個別 asset 及完整 portable 包發布至同一 release，資料型 mirrors 必須供應該版本內容；不得用可變 main 取代固定 tag。

暫用 branch 設定位於 `rust/data/json/rulesets.json` 的 `updater.repository`、`updater.branch`、`updater.sources`；來源使用 `repository` layout，`{tag}` 由已解析的固定 commit 取代。修改資料後沿用 `prepare_data_profiles.py` 更新現行 profile 及 branch inventory，不須修改 Rust 或重新編譯。正式發布時上述 release packaging 指令將 staging manifest 的 branch 區段轉成 release 區段（不修改 source checkout）。未提供 updater 區段即完全停用，偏好未勾選也不會在主程式啟動產生 updater 網路請求。手動更新在獨立原生視窗進行，主程式尚無正式 release 不阻擋測試分支資料檢查。

交換配方 exchange_recipes.json 獨立保存產出 ID、數量、原料及 Zeny，由同一 manifest 驗證。精煉與階級強化的 refinement_budget.json 由同一 manifest 管理，使用台服官方指南及使用者提供之圖表，保存材料穩定 ID、機率、保護數量及升階門檻。
