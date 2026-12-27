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

- **舊 JSON 單向匯入**。接受無版本平面檔與 v1、v2。保留來源檔，解析名稱並確認 ID 後另存原生 v3。移除舊 JSON 匯出需求。PNG 讀取共用角色遷移流程，新圖片內嵌 v3，外層容器維持原版。
- **保留第三方 .roc 匯出**。Tauri 的「匯出 .roc」沿用 ItemSearchApp.py 的 add_effects_from_variables，從原模板複製 Equip、Status、SkillOption、Weapon、SubWeapon 等欄位並套用原始映射，保留未修改欄位。以 UTF-8 JSON、標準 Base64 寫出。固定同一角色與模板，解碼後逐欄比對原版輸出。獨立於角色存檔版本。
- 在 rust/ 執行 cargo test。Python 3.12 安裝基準 requirements.txt 後執行 python verify.py <基準 checkout 路徑>。fixtures/armor.csv 每列為精煉、防具等級、DEF 十倍值、RES。以原版核對所有 63 列。最小 v2 JSON 搭配原版 PNG 寫入器及空白封面產生測試檔。套裝 2000005198 對照關閉與啟用「突破規矩」時龍捲風暴加成空陣列與 [84]。完整角色輸出、實際桌面 PNG 與各職業樣本仍待收集。

## 移植順序與驗收

後續工程驗收契約見 [CONTINUATION.md](CONTINUATION.md)。

1. 解析 Lua 為來源、條件、效果代碼、目標、單位與數值運算樹。裝備含套裝、精煉、階級、卡片及附魔。技能依職業樹驗證等級、增益及觸發。敵人依 ID 載入屬性、種族、體型與抗性。未知語法保留位置並回報。
   - Phase 1 現有裝備資料層先以凍結 Python 的原始裝備 block 邊界比對 TWRO 基底與 USER 覆蓋。`script.rs` 提供共用呼叫與 expression AST，裝備 OnStartEquip 與限時觸發使用相同格式；保留執行順序、括號和不支援的原文行號。此層尚不求值，也不代表全部裝備指令或資料來源已移植。凍結基準的 Windows reference job 已逐筆比對 18,951 筆原始 TWRO 裝備 block；解析 14,274 個非空 OnStartEquip 腳本及 132,769 條語句，語法診斷 0。語法可解析不代表效果代碼、條件與數值求值已等價。
   - `effects.rs` 將一般裝備、套裝及限時觸發可辨識呼叫降階為共用語義型別（原始參數 ID、方向、目標 ID、效果種類、單位、正負操作及未求值 AST）。保留來源及控制流程；不把固定詠唱的毫秒與千分比合併、不提前四捨五入、不將 SetIgnore 解釋為覆寫。未知 opcode、無效 selector/arity 及未審查參數會留下清單。CI 以凍結 Python 檢查 fixtures/effects.json 的 28 個語義案例，另輸出全量 OnStartEquip 語義清冊與未映射位置。凍結裝備表含 72,048 次呼叫及 89 種 opcode，首次清冊發現 4 次小寫 addattrtolerace 額外帶第三參數；原版只取前兩參數，Rust 保留完整原呼叫但不應用第三參數。全量測試已通過 72,048/72,048 筆映射、89 種 opcode、0 未映射、0 未知參數，28 個 Python 語義案例全部通過；此階段尚未實作聚合或完整配裝傷害等價。
   - Phase 1／2 交界：`eval.rs` 提供受限數值 AST 求值與計算上下文；`execute.rs` 依序執行分支、區域變數、暫存及技能狀態，輸出有來源位置的 typed effect 或診斷。保留 Python 每次 / 截斷、// 與 % 的負數規則、條件與數值參數的不同轉換、技能等級 max、職業繼承集合及階級查詢優先序。觸發效果共用求值入口。新增 46 個 Python oracle 案例，涵蓋算術、分支、查詢、暫存與錯誤；原始數值及單位保留，尚不聚合。整數目前使用有溢位檢查的 i128（非 Python 任意精度）；未實作或不支援的查詢保留診斷（例如 GetBuffValue），完整腳本執行差分、負值文字替換邊界及配裝順序仍須驗證。
   - 全量執行差分：獨立 Windows evaluation job 執行 `evaluation_reference.py`，在記憶體中對凍結 Python parser 加入只記錄觀察值的 trace（不改原檔）；四組合成狀態涵蓋精煉 0/9/12/15、不同階級、職業血統、技能、素質及部位，實際完成 14,274 × 4 = 57,096 次腳本執行。Rust trace 逐行比對分支、變數、作用中呼叫的全部 operand（含原版未必使用的參數）、實際 state 更新及可對照的 scalar 輸出、單位與正負符號。輸出來源 ID、行號、profile、差異與統計到 execution-reference artifact；任何差異使此 job 失敗。首輪全量執行 403,330 個 trace step、578,900 個 operand、216,418 個 scalar、11,146 個狀態更新，差異 0，89 種 opcode 實際執行 85 種。另輸出未觸發的來源行與 opcode 清冊，以供下一輪定向補充情境。無差異僅代表本次狀態及對照項目通過，不等於所有旗標/狀態文字、選擇器語義、組合裝備或傷害公式已完成等價。
   - 依照未覆蓋來源追加有界窮舉：四組固定 profile 本身維持不變；僅對剩餘 4,183 個指令位置所在腳本抽取條件及其變數/暫存相依，精煉 0–20、階級 0–4、技能及類別有限域、素質閾值鄰域、職業 membership、部位物品 ID 等生成 Cartesian product。從單一座標到複合條件交錯枚舉，覆蓋即可停止；每一個執行的新增 context 都由凍結 Python 產生 trace 並讓 Rust 重播。每腳本最多 512、全量最多 150,000 個新增 context；`evaluation_search.json` 明列候選域、實際次數、未覆蓋行及停止原因（covered / domain_exhausted / per_script_limit / global_limit）。這是合成情境下的有限域覆蓋，不是所有可能角色 JSON 的完整窮舉；最終以真實 JSON 驗收。
   - 有界搜尋實測：固定 57,096 + 新增 64,247 = 121,343 組，涵蓋 71,678/72,048 指令位置（99.49%）、89/89 opcode、1,389,302 個 trace step、1,452,903 個 operand、502,277 個 scalar、72,684 個狀態更新，差異 0（Actions 52058991063）。370 個未觸發位置仍保留清冊；不可認定為不可達。
   - Phase 2 起點：`aggregation.rs` 接收依實際執行順序排列的 report，以 metric、target ID、direction、canonical unit 組成效果鍵。一般值相加、固定詠唱百分比選最小（正值也生效）、技能授予取最高等級；技能使用/旗標保留集合，吸收、狀態事件保留各自來源，不擅自合併。已取整的十分位數與精確十分位數分別正規化；保留原 opcode 數值、單位、每個執行序號與來源位置。任何執行診斷或整數溢位拒絕回傳部分聚合結果。時間原始值維持毫秒；冷卻依單份腳本先加總再依原版 .2f 轉秒，固詠逐筆 .3f 秒；`timing_seconds` 保留消費順序，不使用 UI 顯示總值。新增 6 組凍結 Python 聚合案例（預設 hide_unrecognized=False），驗證數值輸入序列及非冷卻聚合；尚未驗證完整套裝/BUFF 專用文字路徑、hide_unrecognized=True 的歷史預聚合行為、極端值的 Python 文字格式化及各公式的浮點累加/截斷，這些留在後續配裝與公式差分，不宣稱全角色等價。
   - 多件裝備運算與差分 fuzz：`loadout.rs` 先建立全部部位的 refine/grade/武防等級/武器類別/ID map，共用技能狀態執行去重 prepass、保留每個裝備與卡片/附魔 occurrence，再依既有套裝 owner 與 grade map 執行原始 OnStartEquip。尚不包含基礎裝備素質預算、學習技能樹、限時觸發、BUFF 與最終傷害，caller 仍須提供該階段的素質與技能狀態。
   - `equipment_fuzz.py` 依凍結 job_dict 與 iteminfo 正面判讀的職業限制、部位、等級、孔數挑選合法候選；明確職系使用經審閱的對照，無法確定的職業/卡片部位/附魔不納入隨機池，不冒稱已驗證全部遊戲限制。先枚舉可成立的套裝（裝備套、卡片套、裝備與卡片混合），反向求職業、不同部位、卡片宿主及容量；每輪先隨機排列不重複的套裝，再產生一般隨機配裝。預設尚未驗證雙手武器與盾牌、服飾、附魔專屬表，故初始隨機池只含已辨識一般部位與影子裝備，不生成未確認的技能學習或觸發。初始角色使用 275/60、合法低額素質預算、凍結職業加成與職業血統，裝備素質/完整技能尚待後續公式階段。
   - CI 每個 seed 128 個角色組合，優先測試至多 64 個不同合法套裝。公式移植期間固定 52104792796 與 52133229594 的 Python snapshot；完整移植後恢復 run ID 新 seed。手動 workflow_dispatch 可另加新 seed。先比較 prepass、正式 pass 與套裝順序、每行 trace/operand/數值/state、技能狀態及聚合輸入序列、總值；舊中文 label 只存在 oracle。任何不一致立即寫出 failure.json（完整 ID 配裝、Python/Rust snapshot、第一個分歧），以相同失敗識別有界移除裝備、卡片/附魔、技能、精煉與階級，輸出 minimized.json 及 regression_candidate.json；已達界線時不聲稱 1-minimal。修復後將審核過的候選加入 fixtures/fuzz_regressions，後續每輪自動先重播。支援 --replay <JSON>、--seed、--cases、--all-sets（逐一測試目前可合法放置的套裝）。完整角色與傷害輸出日後接入同一框架。
   - 首輪 CI（52097877687，seed 同 run ID）確認 20 個職業與 2,491 個可放置套裝；第 5 組發現既有中文名稱碰撞，原始 10 件裝備經 16 次縮減得到單件 24292、精煉 0 的 1-minimal 重現。凍結 parser 對 Skill ID 2055/2056 各產生 +20%，名稱均為「二道聖光」，legacy dict 合併為 +40%；Rust ID-based 核心必須維持 +20%/+20% 分開。`fixtures/legacy_key_collisions.json` 只登錄這個已證實的例外，依凍結 opcode 及 skill operand 核對 ID 與每筆數值，仍核對 legacy 合併前後的序列，不將未知碰撞放行；另將最小配裝永久加入 fuzz_regressions。CI artifact 分別記錄已審閱差異（known_deviations.json）、未審閱失敗及候選清冊（eligible_sets.json），不宣稱名稱碰撞與舊版數值等價。
   - 第二輪（52098434997）在第 31 組（含 regression）發現另一個凍結版解析缺陷：套裝 2000002054（裝備 16094、400099）產生「技能【技能ID 2484】傷害(裝備段) +0%」，舊套裝正則擷取名稱中的 2484 當平面值，造成與同一技能的普通裝備聚合鍵不一致。34 次縮減證實兩件裝備即可重現，已固化為 ID-based regression。oracle 只在 opcode、方向、原始 skill operand、該 ID 未被名稱表收錄、原版錯誤鍵值及完整輸出格式一致時，將此已證實的同類 fallback 解析缺陷投影為正確的獨立百分比貢獻；原版錯誤桶及來源仍記錄於 known_deviations，未知問題仍失敗。
   - 固定詠唱公式（`timing.rs`）：全域及同一技能的純時間修正分別依來源累加，再相加轉毫秒；全域及該技能百分比僅取最強減免（即最小帶符號修正，如 -50% 優先於 -30%，不加總）。先將純時間修正套用於原始固詠，再乘 (100 + signed_percent)/100 並於最後依凍結 stage24 取非負值；其他技能修正不參與。範例 3000ms - (1000+100+500)ms，剩餘 1400ms × 50% = 700ms。使用凍結 `stage24_calculate_skill_timing_from_effects` 對照 8 組案例，含正值、分數、指定技能、無修正及歸零。暫未移植其他時間公式。
   - 變動詠唱公式（`timing.rs`）：以凍結 stage24 的 `base_stat = max(0, DEX + INT/2)` 計算 `stat_multiplier = max(0, (100 - sqrt(base_stat/265)*100)/100)`。全域與目前技能的變詠百分比分別保留原始順序加總，再相加為 signed_percent，與素質倍率獨立。原始變詠加上該技能的純毫秒修正，依序乘素質倍率、裝備倍率 `(100 + signed_percent)/100`，最後取非負；無中途 floor 或以顯示精度取整。11 組 fixture 直接取自凍結公式，含 50% + 50% 兩個獨立乘區結果剩 25%、素質門檻 265 上下、裝備減免達/超過 100%、正向修正、技能 ID 隔離及純時間修正。純時間修正目前是公式層支援，既有裝備 Lua 僅產生變詠百分比。後延遲與冷卻見下一項；完整角色接線仍待移植。
   - **後延遲／冷卻與技能等級選取（`timing.rs`）**：全域技能後延遲百分比依來源加總，套用原始 GCD 毫秒後才 clamp；指定 skill ID 冷卻以每個 script 的 sum→.2f 秒 ingress 邊界累加，轉毫秒後與原始值相加並 clamp。保留原始、修正值、倍率、clamp 前後及總詠唱。統一四種時間 array 的 1-based 等級選取，0 視為 Lv.1，超過長度使用末值，空／缺陣列使用 0；沿用既有固詠／變詠函式。10 組 actual Lua→凍結 stage24 oracle→Rust regression、22 項數值欄位逐一驗證（正負、恰好與超過歸零、未選技能、跨 script 取整、各 array 長度及缺漏）；尚未接入正式 skill delay catalog、完整 character pipeline；ASPD 見下一項。
   - **Stage20/25 衍生角色狀態（`status.rs`）**：由凍結 job_dict.py 的 21 職業 HP/SP、20 職業 WPASPD 表生成 ID 型唯讀 `job_status.json` 並逐次核對所有原始表值。HP/SP 保留登出值反推 ceil、基礎/固定值與百分比套用順序、最終 int 截斷及目前百分比 clamp；ASPD 依武器類型、盾牌、雙刀、兩類攻擊後延遲/ASPD 分段計算，原版負 rate 原樣傳入、正值 >1 才除 100；Decimal 半入三位，只有每秒攻擊次數使用 min(193,int(ASPD))，顯示值不強行截頂。素質無詠門檻依 DEX+int(INT/2) 判定，與變詠公式不同。主手/副手直接從同一份裝備 metadata 解析，Static Stat 的 HP/SP/DEF/MDEF 以參數 ID 進入聚合（武器 ATK/MATK 仍為 metadata）；不讓附件覆寫手持種類。凍結 Python stage20/25 直接執行並採集實際中間值，1,617 個職業等級查表、214 組合成案例、41 份真實角色既有狀態投影、6 組實際裝備/重複附件/套裝階段差分。這些驗證不等於尚未完成的 buff/備註/觸發、正式 legacy adapter 或全角色傷害計算。
2. **既有公式與乘區順序是固定驗收基準。** 逐式對照 BASELINE 中的 Python，保留每個加成的套用位置、括號、運算順序、條件分支、上下限、負數整除、截斷與 round 的時點及位數。禁止跨乘區合併、交換、提前取整或以代數化簡改變求值順序。RRF 解析與傷害統計獨立於角色計算。
   - **法系傷害契約**：同乘區效果相加（包括指定目標與全體目標的適用效果），不同乘區依 `_stage17_calculate_one` 固定順序逐段套用。起始為前後 MATK 合成最大/最小值，不可把不同區合成單一倍率。依序為 MATK%、體型%、屬性敵人%、屬性耐受、屬性魔法%、種族%、階級%、特定魔物增傷、SMATK、技能倍率、屬性倍率、MRES、MDEF、MDEF 固定減算、技能裝備段、技能被動段、特殊魔法增傷、紋章、天怒。
   - **物理傷害契約**：後段 ATK（武器、精煉、裝備、特殊增量）先依序經種族、體型、致命塗毒、屬性敵人、階級、特定魔物增傷，再直接加 ATK% 增量，然後屬性耐受與屬性倍率；前段 ATK 為素質段，依自己的屬性規則計算，於此處才合流。ATK% 增量必須各自以**原始後段 ATK** 的 min/max × (ATK% / 100) 取 `int` 計算，不以已乘過種族等係數的值求增量。合流後依序為神威 ATK、PATK、砲彈 ATK、武器修煉 ATK、加油、奇蹟/憎惡、命中增傷、爆擊傷害、近/遠傷、技能倍率、RES、DEF、DEF 固定減算、靈氣劍、後計算遠傷、技能裝備段、技能被動段、C.RATE、特殊物理增傷、紋章、天怒。保留各分支的武器類型、爆擊、延後遠傷及技能條件，不以「是否前後段」的概括判斷取代具體套用位置。
   - **取整與例外**：凍結 `stage17_apply_stepwise` 每個乘區使用 `floor(current * multiplier + 1e-9)`；固定加減項不 floor；物理後段元素倍率為 `ceil(value * element_multiplier / 100)`；前段 ATK、武器基礎、技能倍率及末段多段傷害各有原本的 int/floor/ceil 順序。另有 d_b、shield 分支及特殊技能 ATK、魔物傷害倍率、特殊減傷、正負打擊次數等末段，必須依原版獨立驗證，不能無條件套用一般物理或法系 pipeline。本段是已查證的移植契約，不表示傷害公式或角色計算已完成。
   - 每條公式記錄原函式與分支。按實際執行順序逐步比對步驟代碼、乘區輸入、套用係數、取整前後數值及最終輸出。步驟增減、順序改變或中間值不符都判定失敗，即使最終值相同。
   - 驗收案例包含多乘區同時啟用、零值、負值、臨界點上下與小數捨入。差異報告列出第一個分歧與可重現的配裝資料。公式變動另案審查，禁止為通過測試而覆寫凍結基準。
   - **Fuzz 回歸（run 52104792796）**：artifact 17973728427 的 minimized.json 與固定回歸 `negative-skill-sp-24124.json` 完全相同。裝備 24121/24124 的 AddSkillSP(28, 50/-45) 會使凍結 parser 輸出「技能【治癒術】SP消耗 +-45」，舊文字解析把「+」併入效果鍵。僅在普通裝備效果的 opcode、skill ID、負整數 operand、完整輸出、錯誤 key/value 與正確 key/value 全符合時，在差分投影使用 -45，保留原始桶、來源與差異；Rust 同一 skill ID 正確累加 +5。重播同 seed 另驗證 540045 的技能 2594/2595 同名碰撞（兩個 +10% 不應合併），以及 27210 的 SetInvestigate 實際須設定 used skill ID 266；後者修正 Rust 執行與聚合而非 oracle。三組新增永久 regression，原 seed 128 組及全部 5 組固定案例本地通過。未知差異仍 fail closed。
   - **Context 生命週期**：`ContextInputs` 明確區分原始玩家/請求輸入（含 learned/selected skill seed）與單次可變 `Context`；兩個 LoadoutCatalog 公開計算入口均先 reset，角色入口再以 ID 設置職業與初始素質。prepass/正式 pass/套裝同輪共享狀態，私有 evaluate_passes 不重置中途狀態；逐 script 建立 Scope，結束清除 current_slot。使用同一 Context 穿裝→脫裝→空配裝→重穿、切職業/原始素質及 skill inputs，逐欄比對 fresh Context 與全部 report/trace；驗證裝備授予技能、SetInvestigate used 266、原始 learned/used skill、套裝讀取及 raw stat 上下文不殘留。未接入後續技能階段；其中 body-only oracle 的變數 seed 仍限於測試/既有腳本邊界。
   - **Type/Stat 單一資料來源（`item_metadata.rs`）**：每項物品在唯讀 LoadoutCatalog 只解析一次，依 ItemKind/ItemField 使用單一位置表；同一個 ItemProgram 持有 metadata 與已 lower 的指令。保留空位置、顯式 0、缺漏與原始行號；無宣告/缺欄位依凍結語意預設，非空非法數字、畸形或重複宣告明確報錯（物品 ID、欄位、行、位置）。缺 Type/其他 Type 的角色素質沿用 legacy armor fallback，但不偽造防具/武器 metadata。所有裝備/附件/套裝取用同一份資料；公開 readonly item_metadata 提供後續公式，Context 預載武器等級/類別/ATK/MATK 及防具等級。對照凍結 _prepare_equipment_context 全部 18,951 個 raw block 的 5 個 metadata 值，連同既有 12 素質映射驗證；另測空欄不位移、缺漏、無 Type、箭矢、錯誤及同一 catalog 的兩入口一致性。
   - **角色素質第一階段（`stats.rs`）**：以 12 個型別化素質及原始 get / AddExtParam ID 計算，`data/json/jobs.json` 固定 22 個職業 ID（含 0）、完整 Job 補正與 GetPureJob 家族；Job 加成依 include_job_bonus 開關，不按 JobLv 比例推估。先從主裝備第一個 Stat 陣列依 armor/Mweapon/Rweapon 等類型取得 base_equip，Lua 前設置 base/job/equip/total 與 AGI/DEX focus；卡片、附魔、套裝及動態效果不進初始 focus。正式配裝 stage 依各次執行加入原始 Stat 和 Lua 效果，以 ID 聚合、同一素質依來源順序加總後向零截斷；總素質 = base + job + equip，base_equip 不重複加入。對照凍結版 precompute_base_equipment_stats、calculate_stat_breakdown 與 calculate_equipment_effects。`LoadoutCatalog::evaluate_character_stats` 僅接入裝備／卡片／附魔／套裝的素質階段，不包含備註、攻擊觸發、選取／被動／延後技能增益；原始 Stat 的 HP/SP/DEF/MDEF 已隨狀態層接入；既有 body-only 配裝 oracle 入口維持不變。後續技能 stages 重用 breakdown/sync，不另建公式。`stat_reference.py` 驗證全部 18,951 個 raw block、22 個職業與 4 組合成配裝階段（含 Job 開關、重複附件、套裝與 focus），以及 41 份真實可計算角色各主裝備唯一 ID 解析後的 base_equip/focus、原版數字效果序列投影的全 12 素質拆解。14 份 slot rejection 留在原版既有驗證；此測試不代表 Rust 完成真實角色全程差分。未知職業 ID、重複部位、無法唯一解析的真實主裝備在相應入口不猜測。
   - **可獨立更新的數值資料**：`data/json/combat_tables.json`（schema v1）保存屬性相剋、武器體型百分比、DEX 系武器 ID、各等級/品級精煉規則係數；`CombatTables::load/read` 單次解析並驗證重複 ID、完整性、資料形狀及版本，以唯讀 reference 注入攻擊與傷害階段。職業資料 `jobs.json`、`job_status.json` 亦以外部 load/read 載入，Core 不編入預設資料。公式順序、Schema 欄位與數值取整屬程式契約，不是可任意改寫的查表資料。Windows core artifact 同附資料。測試固定凍結數值並另驗證替換單一係數不影響無關查表結果。
   - **傷害基礎階段（`attack.rs`、`combat_tables.rs`）**：武器精煉/P.ATK/S.MATK、屬性及體型查表、前後 ATK/MATK、DEX 系武器、EDP/Magnum/Maximize Power/地符/浸透勁/七屬性/魔力增幅等 Stage17 基礎分支、CRI 與 DEF/MDEF/RES/MRES 係數；ATK%/MATK% 保留為後續乘區輸入，未提前乘算。箭矢與砲彈分別以型別化效果進入聚合；基礎公式使用共享 metadata/context 與 ID。凍結 Python 自動觀察其 Stage17 中間值，924 筆精煉、400 筆屬性、100 筆體型、327 組合成與 6 組裝備階段；真實角色原版 reference 執行中同步擷取傷害基礎投影，不重跑完整角色。這並非正式 legacy adapter、技能公式或最終傷害驗收。
   - **傷害乘區（`damage.rs`）**：共用型別化 Stage/Operation/Lane，依凍結版物理/法系/d_b/盾牌分支順序執行，記錄每步最大/最小輸入、加數或倍率、取整前後；物理 ATK% 加算與屬性 ceil、後計算遠傷、技能裝備/技能段、特殊增傷、減傷、追加傷害和負 hit 均分皆獨立驗證。94 組合成、178 分段/4,968 步，40 份真實原版投影、101 分段/2,769 步；真實 trace 同原有 reference 計算執行，不重跑。技能公式結果目前為獨立輸入，技能 ID 效果不使用名稱；原版投影的技能名稱數值只用於此階段對照。技能規則選擇、公式求值與 multi-segment 彙總另有獨立差分；完整 Build 仍待接線。d_b 測試並非所有 HP/特殊技能公式完成。
   - **真實角色 corpus**：`fixtures/real_builds/` 收錄匿名化 Legacy JSON（不修改語系或猜測 ID）。原始 59 份經凍結 runtime 遊戲名稱白名單、欄位/公式白名單與去敏前後數值 projection 比對，保留 55 份、8 職業，其中 40 有傷害結果、14 為凍結版部位驗證拒絕、1 無傷害結果。3 份有無法確認的物品名稱、1 份移除自由文字後額外的 legacy 效果鍵消失，皆隔離且不公布原檔。原始來源、檔名、私密文字與魔物自訂標籤不進 repo；保留 3,418 條核准數字 Lua 呼叫及既有配裝/技能/素質/目標數值。`real_build_reference.py` 每輪 reference job 重跑 frozen CharacterBuild facade，檢查 fixture 已去敏且 outcome 未變，輸出素質、狀態、套裝、效果序列與傷害 oracle 到 `target/reference/real-builds.json`。14 個拒絕案例照原版保留，不設定 ignore_slot_restrictions，不當作已證實遊戲違規。中文與多候選名稱僅作 legacy 讀入測試，未選擇/改寫 ID；完整 Rust CharacterBuild 差分尚待接線。配裝本身可能具有唯一性，匿名化不等於保證無法從遊戲外部識別。
3. 實作 v3 讀寫、舊 JSON 匯入、PNG 嵌入與第三方 .roc 匯出。驗收舊 JSON → v3 → 重讀、重名、缺漏、損毀、未來版本拒讀與 .roc 對照。線上版 API 相容已排除。
4. **桌面採 Tauri 2**。WebView 處理操作與顯示，透過 typed invoke 呼叫薄層 commands，傳入版本化資料與 ID，回傳結果或欄位錯誤。Rust 核心獨立於 Tauri。中文標籤由集中語系表依 ID 或公式代碼取得。沿用桌面操作流程，逐項驗收配裝、技能觸發、比較、圖片專案與重播。使用單一前端。
5. 每個模組接入差分測試後才替換。Windows Actions 檢查 fmt、Clippy、測試、release 編譯及測試產物。UI 接入後增建 Tauri 安裝包測試。徵集匿名職業 JSON 時記錄版本、區服、職業、技能、目標與開關，逐欄比較相同資料下的 Python 與 Rust 輸出，差異須可追溯到公式及案例。

- CI 快取：reference 以 frozen/requirements.txt 快取 pip，loadout 使用固定 Python lock 快取 pip；四個 Windows job 保留 Cargo cache 與 --locked。evaluation 只快取固定 Python oracle 的三份輸出（profiles、trace、search），key 包含凍結 commit/tree、實際 checkout/data 指紋、所有本地生成器 import 依賴、固定 CPython 3.12.10、精確 Python 套件版本、平台與 runner image，無 restore-keys 且不含 Rust 源碼。全新 venv 僅在 miss/無效時根據 lock 安裝、pip check、比對全部實際版本，再生成並驗證。hit 逐份驗證 manifest、SHA-256、案例/覆蓋率/格式（57,096 base + 64,247 targeted），仍執行完整當前 Rust 差分。無效 exact cache 重新生成；GitHub cache 同 key 不可覆寫，若反覆無效需移除壞 cache。重構期間獨立 loadout corpus cache 固定兩個已驗證 seed（52104792796、52133229594），各 128 組及至多 64 個合法套裝，只保存數字 ID 配裝、合法套裝清冊與凍結 Python 原始 snapshot，完整 key/manifest/SHA-256/案例/格式驗證；每次執行全部 Rust 比較，regression 仍由凍結 Python 即時執行，每次發現差異用 live oracle 重播與縮減。為維持 ingress/縮減契約，loadout hit 仍需安裝已鎖定的 Python 依賴（pip cache）。手動可追加不快取的新 seed；公式完成後恢復持續隨機。絕不快取差分通過結果或發行產物；其餘 reference 仍重新執行。

### 技能公式資料與擴充契約

`skill_formula.rs` 使用共用 AST 的受限數值表達式方言，保留 Python 除法、floor、取整及條件公式語意；舊中文變數僅在資料入口正規化。`SkillRuleCatalog::load_csv/read` 載入凍結版技能資料，`SkillRuleSpec` schema 1 為可序列化的公式編輯契約，`with_rule/without_rule` 產生新唯讀快照，不需修改共用乘區；單次 formula_override 不改 catalog。`SkillPlan::calculate` 統一技能段、combo、特殊增傷、hit 及 legacy 顯示彙總。現有定向裝備效果使用官方技能 ID，自訂技能使用獨立 ID，尚未開放以自訂 ID 定向的裝備效果。公式執行有有限數值、指數及段數守衛。

凍結技能公式 census：256 筆規則、6,987 條表達式、23 個原版拒絕案例；技能計畫/乘區差分包含 94 組合成及 40 份真實原版投影，178 + 101 個分段、4,968 + 2,769 個步驟，另驗證新增/替換/移除規則後無關技能結果不變。以上不是 Rust 從原始 Build 完整進入計算的端到端驗收。

### Buff 與被動技能階段

沿用交接版 `buff_entries.json`（schema 1，205 個穩定 custom ID），以及原始 `skillbuff.lua`（42 個官方技能 ID）。共同 AST→語義→執行→聚合；保留裝備 metadata 預讀、主動技能狀態 prepass、裝備/套裝、普通 Buff、被動、依 total stat 延後之 Buff 的順序；prepass 不累加效果。保留數值型體型無視 flag，數值與狀態分離。新 `CharacterEvaluation` 接受 typed BuffId、原始技能順序及 immutable ContextInputs，`CharacterEffectResult` 提供各階段報告與完整聚合。凍結 oracle 比對 333 組的三階段素質、所有數值 bucket identity/total、技能 state 與體型 flag；重用 Context 與全新 Context 比對。這是合成配裝的模組接線，不是原始 legacy JSON 端到端驗收；notes、裝備觸發、合法性與 facade 仍待完成。

### 裝備觸發與數值備註

沿用 Dot schema 1 的 `skill_triggers.json`／`attack_triggers.json`，不再依靠中文名稱作為觸發或運算 key。新 `evaluate_character_effects` 保留 skill-tree note prepass、裝備預讀、各槽 ordinary effect→數值 note→已勾選攻擊觸發、套裝、技能觸發、普通/被動/延後 Buff 的原順序；來源以 `EffectOrigin` 型別與穩定 ID 區別。技能觸發門檻只使用角色已學 snapshot，重複來源 ID 採套裝的右手優先 owner 語意，攻擊觸發則綁定精確裝備/附件 occurrence。Rule catalog 的 availability/choice 介面供 UI/API 查詢；勾選表示已觸發，不以 chance 折算。25 個原版 trigger-only attachment 需 iteminfo 證明存在才登錄。凍結比較 282 組技能條件、692 組攻擊執行、兩組複合效果順序與 25 個 attachment，保留原版 raw trace；目前不代表合法 Build、完整傷害 facade 或正式 legacy 匯入端到端通過。

### 結構化裝備來源與合法性

`LoadoutCatalog::read_with_overrides` 唯讀載入官方 Lua + Dot 的 schema 1 `equipment_overrides.json` + 保留的 `equipment_overrides.lua`；同 ID 完整取代，而非疊加。不在正式入口載入舊 USER_EquipmentProperties。26 個純數值項目直接使用共用 ItemMetadata/Stat layout，保留 Lua 經現有執行器；舊 reader 僅用於原始資料對照。全 18,951 項 metadata、語義指令、套裝引用等價；固定 fuzz probe 使用新版 loader。

`legality::PlacementCatalog` 由已驗證的來源規則建構，提供 `equipment_candidate`、`attachment_candidate`、`validate_piece`、`validate_loadout`；後者傳回綁定 catalog 的 `ValidatedLoadout`。以穩定 ID 驗證裝備職業/等級/部位、互斥、精煉/階級、卡片/附魔物理位置、宿主與程式存在性。cards/enchants 均為四個同位置的稀疏向量，不得重疊，未確認的附魔不視為合法。樣本規則已以凍結資料矩陣驗證（936 裝備 + 60 卡片候選、瘋狂兔寶寶-LT 專屬附魔）。全量官方來源登錄、特殊欄規則、技能樹合法性和正式 Build facade 尚待接線；目前不能把有限樣本資料用作宿主放行依據。

### TWRO 官方合法性登錄與石碑

`ItemInfoCatalog::read`、`SourceRules::read`、`OfficialPlacements::register` 由現有官方 source 與版本化 placement profile 取得正向 ID 證據；先讀一次供 Core/桌面/API 共享。具體附魔使用 Dot 原 occurrence parser、唯一 DB code、宿主 ID/物理位置；服飾以明確 slot-scoped 規則獨立註冊。凍結 iteminfo 13,291 facts、235,811 組 candidate 檢核；正式基本 registry 有 6,941 equipment、1,221 cards、34,603 host/socket enchant routes、383 costume-slot rules。仍未確認的職業/等級、缺程式、投射物及寵物等，透過 PlacementAudit 列出 ID 而非猜測或默認允許。

符文石碑透過 `RuneCatalog` 和 `RuneSelection` 獨立表示 group count/refine。僅在存在官方 monument ID 及效果程式時，缺群組資料採原版明文的 0..6 fallback，並回傳 LegacyFallback 證據；已知 group limit 則嚴格檢核。 `evaluate_character_effects_with_rune` 由 Core 生成 get(263)/get(264) 與 slot100 legacy projection，共用原有程序，不將石碑群組混成普通 grade；43 個 official limits、37 組原公式 trace 與移除重算回歸。完整 Build facade 尚需接入其餘特殊狀態。
