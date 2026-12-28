# 後續重構驗收契約

凍結基準見 BASELINE；與 README 的既有公式契約並行，不修改上游範圍。以下是待完成工作，不能將模組級測試視為端到端完成。

1. 每次先核對分支 HEAD、最後 Actions、現有實作及測試。只重播失敗案例和必要回歸；已通過部分不重寫。已知舊版缺陷必須以原始 opcode/ID/數值/輸出證明，保留原始差異，不放行未知差異。fuzz 保存第一個分歧、完整配裝、seed、最小重現，後續固定回歸。
2. 玩家輸入與單次計算衍生狀態分離；配裝與職業切換不得殘留 enabled/used skills、metadata 或素質。prepass、正式 pass、套裝在同一輪共享必要狀態。以穿裝→脫裝→重算及職業/配裝切換與 fresh Context 比較。
3. Type/Stat 單一結構化解析來源，位置、空值、缺漏、錯誤一致；Lua AST→語義指令→執行→效果聚合→公式分層。裝備、套裝、技能、攻擊觸發共用效果模型。
4. 完成技能/備註/觸發階段、衍生素質、ASPD、後延遲、冷卻、前後 ATK/MATK、特殊技能及傷害。逐階段比對輸入、乘區、取整前後、中間值及結果；中間錯誤即失敗。法系、物理、邊界值、特殊分支固定 regression + 合法配裝 fuzz。血量系例外先標記再審，未驗證不得宣稱完整。已接線的模組級差分涵蓋角色素質、HP/SP、ASPD、詠唱/後延遲/冷卻及 Stage17 基礎前後 ATK/MATK、精煉、CRI、目標 DEF/MDEF/RES/MRES；傷害各乘區與單分段（含 d_b、盾牌）已有獨立差分，技能資料/公式、分段計畫與總傷害已有模組級差分；已接上主動/被動技能及依 total stat 延後的 Buff 聚合；已接上槽位備註、裝備觸發與技能觸發。仍需正式 Build facade、合法性、真實 Build 全程差分。技能資料應可依 ID 編輯/新增、替換與移除，保留原版 CSV Editor 與單次 formula_override 功能契約；公式不是 Rust 硬編碼，僅由 Core 的受限語義執行。
5. 原始匿名 Legacy JSON 經正式 adapter 解析 ID 型 Build；不得預先轉換 fixture 迴避相容性。依官方 ID、宿主、部位、附魔資料辨識，歧義報錯。舊 JSON→Rust 計算→v3 新檔→重讀→再算，PNG 外層格式保留，獨立 .roc 匯出，原檔不可覆寫。已獲使用者確認的名稱：22周年紀念(雙重) 對應 313524；瘋狂兔寶寶-LT 的技能後延遲Lv.3 對應 310853（不能誤取 4950）；P.S. 人類備註不是數值效果。這四份樣本尚待正式相容驗收再納入；既有 55 份匿名舊 JSON 保留。
6. 穩定的額外 Python 邏輯直接移植 Rust；高頻變動的資料/可表達規則優先 Lua，純數值/ID 查表使用版本化 JSON；屬性、體型、DEX 武器分類、精煉係數、職業素質/HP/SP/ASPD 表自外部載入唯讀共享，不能以中文為計算 key。以 ID、型別與階段規則介面擴充，版本化輸入/輸出及錯誤；不得任意寫全域狀態或繞過公式。未來確有獨立更新需求且 Lua 不適合，才考慮 Rust crate DLL/SO 等形式；現在不預建 loader、WASM、worker。成熟規則納入 Core 時避免重複執行。驗收增加/替換/移除特殊規則不需改共用公式，其他角色所有結果不變。
7. Core 獨立於 Tauri/WebView2，readonly catalog/rules 可給桌面/伺服器共享，每請求獨立 Context；不每請求重載/解析資料或 spawn bin。暫不做線上 API 相容。UI 由使用者另交 dot 實作，Rust Core 僅提供 typed commands 與集中語資所需的資料/介面契約，不引入 Tauri/WebView2；正式執行不依賴 Python，Python 僅開發/CI oracle。
8. CI 固定 Cargo.lock、--locked、Cargo/pip cache；允許按完整 identity 鎖定並逐次完整性驗證的固定 evaluation Python oracle 與合法固定 seed 配裝的原始 Python snapshot 快取；每輪完整重算 Rust，regression 仍即時執行，真隨機結果不快取。完整公式移植後恢復每輪新 seed，期間可手動追加。不得快取測試結果或跳過必要測試。維持 fmt、Clippy、單測、差分、fuzz、Windows release build、artifact。每階段以可追溯 commit 驗收，不無限重試。

## 分工

本分支專注計算與 domain：typed Build 輸入/輸出、技能/Buff/觸發與合法性、共用 facade、比較與多技能連段的核心能力。Dot 的 IO/Tools、資料、Desktop/IPC 及 Core 分層已合併於 `22dde7c2dbc8cdf08b90ee9614dc0799a93dd356`（Actions 52199604440 全綠），不再 cherry-pick 或重作。Dot 後續負責 UI 接線、Windows 整合驗收；不修改更新器、不以假驗證放行。

### Buff 接線

採用 handoff 的 schema 1 `buff_entries.json` 原始 205 個 stable custom IDs（baseline 暫存於 `rust/data/`）。兩個慈悲術的 AddExtParam 呼叫補上缺少的外層右括號，凍結 Python 未改，oracle 逐字核對修正及原計算結果；Dot 整合時須同步該資料及 registry digest，不雙載 JSON 和 Python/Lua 版本。42 筆被動技能由原始 `data/skillbuff.lua` 載入，兩者共用 AST、語義、執行與聚合。公開入口 `BuffCatalog::load/read`、`BuffId`（serde custom:32 hex）、`LoadoutCatalog::evaluate_character_with_buffs(CharacterEvaluation, &BuffCatalog, &mut Context)`；保留原 equipment-only 入口。結果包含 prepass、selected/passive/deferred 報告、after_equipment/before_deferred/final stats、完整 numeric buckets 與每輪 Context。源頭 `EffectOrigin` 區分 Item/Buff/PassiveSkill，取代原 report/instruction 的 item 欄位；既有 handoff IPC/IO 無依賴該欄位。固定 333 組凍結差分涵蓋全部 selected、42 passive × 3 等級、跨階段 GUSklv、移除裝備及技能後與 fresh Context 一致。槽位 notes、skill/attack triggers 已於下一階段接線；完整合法性與相容入口仍待完成。

### 完整效果管線接線

採用 handoff 原始 `skill_triggers.json`、`attack_triggers.json`，各 83、346 條規則及 140 個既有 Buff binding。新 `SkillTriggerCatalog`、`AttackTriggerCatalog` 共享 Lua AST/語義/執行器，資料 schema 1 拒絕未知欄位。呼叫 `LoadoutCatalog::evaluate_character_effects(CharacterEvaluation, &BuffCatalog, &AuxiliaryInputs, &mut Context)` 可傳入 typed `SlotNote`（只接受已分類的數值語句）、精確 `AttackSelection`（slot + Socket + TriggerId）、動態官方技能 ID 與明確 slot_order；任一裝備/卡槽不符、重複勾選、過期或未符合條件者回報錯誤。Skill tree note 預讀後保存角色已學 state，裝備臨時賦予不會滿足學習門檻；正式 pass 每槽裝備/附件→note→attack trigger，套裝之後才執行 skill trigger，再接原有普通/被動/延後 Buff。另有 available/choices API 供桌面/API 使用，無須自行推斷觸發條件。Chance/Seconds 只作規則 metadata（包含 0.3% 或未知秒數），勾選表示已觸發，不折算機率；未知數值或追加攻擊文字不作未驗證的傷害公式。25 個僅有觸發資料的卡片/附魔比照凍結版，只在 iteminfo 確認 ID 存在時使用 `read_with_trigger_attachments` 登錄無 ordinary effect 的 metadata，不等同合法性。

凍結對照：282 組技能條件（83 正例與對應反例）、692 組攻擊觸發執行（346 × +0/+20）、兩組完整合成配裝順序回歸、25 筆 trigger-only attachment census。執行 trace 比對原版條件/操作數/數值/冷卻中間狀態；複合配裝另比對三階段素質、技能狀態、指定 ID bucket 及貢獻順序、fresh Context。官方資料合法配裝檢核與舊 Build 端到端仍非上述合成測試所涵蓋。下一步整合 `equipment_overrides.json` 與正式 domain validation/facade；不得同時載入同一規則的新舊表示，或讓 note / raw context 在正式 facade 繞過合法性。

### 結構化裝備覆寫及合法性核心

完全採用 handoff 原始 `equipment_overrides.json` / `equipment_overrides.lua`。正式資料入口 `LoadoutCatalog::read_with_overrides(official_lua, custom_json, custom_lua)` 以穩定 ID 整筆覆寫官方項目，26 個純數值項目直接構成 ItemMetadata，保留 410211 的 Lua 語義程式及 9999999999 的空佔位；不重建 Lua、不再載入 USER_EquipmentProperties。JSON schema、重複 ID、保留 Lua 缺漏/未登錄、數值型別均驗證；舊 raw reader 仍留作凍結對照。新版 structured metadata 的來源行為 0（無 Lua 行號），不是數值差異。固定 fuzz probe 已改用新入口；原始 Python/reference 仍使用凍結舊表。全 18,951 個 ID 的 lower 後程式、metadata 及套裝引用完全等價；26 個轉換項目另比對靜態 effect events。Windows artifact 包含兩份資料；Dot 合併時直接使用其既有 canonical 路徑，避免再複製載入。

`legality.rs` 提供唯讀 `PlacementCatalog`，接受來源解析後的正向 ID 證據 `EquipmentRule / Placement / CardRule / EnchantRule`；明確處理職業、BaseLv、部位、左右、互斥、精煉/階級範圍、物理洞數、卡片目標及精確宿主/附魔槽位，並要求 LoadoutCatalog 存在可用 metadata/program。單件 `validate_piece`、完整 `validate_loadout` 及候選查詢共用規則；`ValidatedLoadout` 綁定玩家、裝備與兩份唯讀 catalog，不以 UI flag 或同名作證明。與 handoff v3 一致，cards/enchants 都用 0-based 四個物理位置，重疊一律拒絕。未知職業、未知規則及欠缺 custom program 均 fail closed。此接口是**已實作的驗證引擎，而非已完成官方全量規則載入器**：官方 TWRO iteminfo、職業/雙持、服飾/影子、特殊欄及附魔來源的完整 ID 規則登錄仍待接入（附魔取得機率、材料及升級流程屬 Tools，不是配裝合法性）。本階段 936 個凍結 iteminfo/職業/等級候選、60 個卡片位置的矩陣及 460020→slot 3→310853 官方附魔證據；4950、錯宿主、錯槽、職業/等級、實際洞數、重疊及武器/盾牌別回歸。不使用這份有限測試 catalog 作正式 UI/legacy 放行。下一階段接入所有官方證據與技能樹/技能點檢核，再將已驗證的完整 Build 交給角色/傷害 facade。

### 全量官方資料正向登錄、符文石碑

`item_info::ItemInfoCatalog` 原生載入 TWRO iteminfo 與 USER 覆寫，保留原始 ID、名稱、resource、描述、洞數、缺漏 ID；可供 Dot 的 NameIndex 共用，避免再解析同一來源。 `official_placement::SourceRules::read` 只在 ingress 解析原版 `equipment_slot_rules.json` 的語系欄位，搭配 Dot 原始 `legacy_job_names.json` 與 schema 1 `placement_profiles.json` 將部位、職業家族及武器類別正規化為 ID。純名稱不是運算 key。 `OfficialPlacements::register` 消費唯讀 iteminfo、已載入的 LoadoutCatalog、來源規則、DB code/附魔 occurrence tables；不每次請求讀資料。 `enchant_source.rs` 採用 Dot `tools/enchant.rs` 的 occurrence parser 及 `item_db` 原始實作，保留原表號重複的各 occurrence，不以合併後表推斷宿主。Dot 合併時以此共用資料 reader 代替重複解析，UI/材料/概率等 Tools 仍保持原責任。精確 ID code 必須唯一，宿主和附件均須正向資料與計算 program；不以同名猜測。原版服飾名稱規則只作載入時槽位分類；`SlotEnchantRule` / `validate_slot_enchant` 可辨識無宿主的舊服飾石（含 313524），不等於普通洞數或通用免驗證規則。正式無宿主服飾效果仍待 Build facade 接入。

凍結比對 13,291 個原始 iteminfo facts，類型／部位／洞數／職業／BaseLv 完全一致，另驗證 235,811 個 native 正負裝備候選及等級邊界。登錄 6,941 件裝備、1,221 張卡片、34,603 條精確附魔、383 條服飾槽位規則；未辨識不放行，以 `PlacementAudit` 按數字 ID 分類保存。雙手武器類別完全對照 frozen STAGE21_BLOCK_LEFT_WEAPON_TYPES；左手雙持採保守的職業及類別證據（4254: 1/2/6；4304/4305: 1），在完整裝備時必須有右手武器；頭具佔多部位需互斥。此雙持白名單及精煉/階級上限的證據仍可更新/人工覆核；不是把 Python UI 的所有寬鬆行為照搬。保留先前 fuzz 對於無「系列」的舊職業名稱不自行升格。未確認：1,768 個職業限制、85 個等級格式、86 個投射物的武器／技能搭配、141 個寵物特殊狀態、362 個標示為物品但欠缺計算 program，以及不明部位/類型；這些並非已證實非法，須接入可靠資料或使用者覆核。不能只因能計算而宣稱合法。未載入非 TWRO（KRO）規則。

石碑採用 Dot 共用 `query_tables.rs` data-only Lua reader。 `RuneCatalog::read(runesystemid, Option<runeset_info>)` 僅依官方 RUNESETIDTBL 確認穩定 ID，逐筆 RuneSet_SlotList 保留群組數；缺漏、重複、未知符號或不完整 6 格者保留獨立診斷及 `RuneLimit::LegacyFallback`。原版 _sync_rune_grade_limit 明定 rune_max_groups 不存在時預設 6（UI 0..6）；這是相容上限而非官方驗證的群組數。未知 ID / 缺程式不放行，ID 來源整份缺漏不能從名稱或數字區間推測。 `RuneSelection` 以專有 groups/refine 輸入，`ValidatedRune` 綁定計算 catalog，以 `evaluate_character_effects_with_rune` 導出單一 get(263)/get(264) 及 slot100 原版效果順序；groups 5/6 不被普通 grade 4 上限誤擋，衝突 raw get 或重複 monument slot 明確拒絕；分開的 rune refine 目前沿底層 0..20 輸入界線，實際可升階上限仍需按完整升級資料確認。測 43 個凍結群組上限、37 組原始 formula trace/數值、資料殘缺/缺程式、移除後重算與 fresh Context 一致。此次不修改官方更新器或原 Python oracle。

下一階段：技能樹穩定 ID / 點數 / 前置合法性、投射物／寵物及其他未確認規則、宿主缺席時的服飾效果 occurrence，正式 Build facade 對接 Dot IO。維持已確認案例的完整 CI、固定 Python oracle cache 和 regression；新 script 只輸出待比對的 reference，不快取通過結果。

### 技能點數與第一階段角色 facade

`RuntimeCatalog::skill_allocation(job_id)` 提供啟動時原生編譯的唯讀 `SkillAllocationTree`，共用現有 skill tree profile、職業鏈、SkillIndex。不從 UI layout 推定點數，轉職分區依官方原始頁面首次出現的技能，未定位技能依凍結桌面放在末區；轉生頁合併點數。技能以官方 ID 進入計算；不把傷害選單滿等、裝備授予等級或自訂傷害公式當作已學技能。 `inspect/validate/edit` 提供結構化點數、違規與編輯結果：前置自動補點、逐轉解鎖、任務/靈魂技能免點數但不可直接加減、減點連鎖清除。依 frozen desktop 使用每轉完整上限，不用傷害公式的 JobLv 輸入重新裁切技能點數。原版桌面與 Web 自動補點不同；以桌面為基準。原桌面加點未檢查超支，Core 交易式拒絕超點 candidate；對於減點後仍有不相干後轉技能者保留原版行為並明確回報區塊未解鎖，不把它當成合法 Build。無完整官方技能頁面的 4355 仍回報來源缺漏，0 是空白職業。固定 `skill_allocation.json` 由 `skill_allocation_reference.py` 直接抽取 frozen 的桌面原始方法（只 stub UI 呈現）生成；20 個職業全部分區、1,471 組初次加點與減點逐案比對，加上超點／前置及錯誤來源等 native regression。固定結果提交版本，不每輪重新生成。

`RuntimeCatalog::calculate_character(CharacterRequest)` 為第一階段嚴格入口，基於既有 `Build` 與 typed request，先驗證實際裝備、職業與技能點數，再以 request-local Context 接入普通裝備／附件／套裝、數值備註、Buff、技能／攻擊觸發、已驗證石碑，計算效果、各階段素質及 HP/SP、ASPD、無詠門檻。JobStatusCatalog 於 RuntimeCatalog 啟動時載入，無每次請求重新解析。固定 slot 協定順序（非 UI layout 或 DTO 排序），保留學習技能的輸入順序，不讓裝備/技能備註自行覆寫已學列表；使用已驗證的既有 stage 公式。效果階段讀取原版手動 HP/SP；計算後的 HP/SP 屬 status 結果。帶有目標 ID 的請求必須供應同 ID 的已解析 Monster，不用名稱猜測。修正：本入口拒絕未知欄位/slot、非法技能點與裝備、未知 rune、直接使用普通特殊槽或 slot102 舊技能 note；避免既有 UI 部分 projection 誤被視為完整合法結果。

新增 `character_facade_reference.py` 對 frozen calculate_character_build 的 6 組合成合法角色生成固定效果／HP/SP／ASPD／無詠結果，`character_facade.json` 每次由 Rust 實際重算並比對；穿脫裝、切職業、石碑移除、錯職業技能、錯部位與 slot102 繞過另做 regression。**不是 55 份真實舊專案端到端驗收**。本階段尚未接 native/legacy project adapter、寵物、獨立槽附魔及 confirmed legacy attachment、完整空槽狀態、傷害／減傷與技能時間／連段／ROC facade；物理孔位的 card/enchant 混用 occurrence 順序須於後續附件接線時獨立驗證。UI/IO 未修改、未移除已有 partial projection 診斷。後續先接入上述 domain 狀態及傷害公式再進行真實 Build 全階段差分，不能以本階段的合成 fixture 取代原始舊檔。
