# Rust 依賴與效能盤點

基準：`38a5892b9b10bc8b223ea24e450f3d263000af3b`，分支 `refactor/rust-performance`。本輪不修改資料格式、計算公式、取整、裝備合法性、API 權限及存檔契約。

## 1. 實測環境與方法

- 2026-12-30，Linux x86_64 cloud，Rust stable 1.101.0，`cargo build --locked --release`。
- 使用既有 `ro-host-core` 的 `ui_parity_harness`，載入相同 repo 的原始資料及匿名 `case-001.json`；每組暖機後 30 次請求，啟動 3 次，回傳值做排序後 JSON SHA-256 比對。
- 數字含 native projection、序列化、程序間管線往返與 Python 讀取，**不是純 Core 公式計算時間**，也不是 Windows WebView2 繪製或實機記憶體。每次程序啟動重新載入，但 OS 檔案快取可能已暖，不稱為冷磁碟測試。
- 使用相同測試執行緒數（4）測量 Persistence integration test 的執行時間，不把第一次編譯納入。

重現：

```sh
cargo build --locked --release --manifest-path rust/desktop/host-core/Cargo.toml --example ui_parity_harness
python rust/desktop/scripts/benchmark-native.py rust/desktop/host-core/target/release/examples/ui_parity_harness
cargo test --locked --release --manifest-path rust/desktop/host-core/Cargo.toml --test persistence -- --test-threads=4
```

若指定 `CARGO_TARGET_DIR`，請改用實際產物路徑；Windows 加 `.exe`。測試腳本需 Python 標準函式庫，正式程式不依賴 Python。

## 2. 首輪前後比較

| 指標 | 基準 | 優化後 | 備註 |
| --- | ---: | ---: | --- |
| 全物品空白分頁查詢 p50 | 168.274 ms | 9.760 ms | 21,452 筆，100 筆/頁，約 17.2 倍 |
| 全物品空白分頁查詢 p95 | 243.541 ms | 15.069 ms | |
| 「雪花」全物品查詢 p50 | 70.932 ms | 57.461 ms | 473 筆，約 19% 降低 |
| 「雪花」全物品查詢 p95 | 95.377 ms | 65.558 ms | |
| 頭上合法裝備選擇 p50 | 6.764 ms | 6.642 ms | 832 筆 |
| 角色 live projection p50 | 39.809 ms | 37.321 ms | 未修改此路徑；差異視為量測波動 |
| Live projection 回傳 bytes | 487,381 | 487,381 | 完整 JSON 不變 |
| 原生程序啟動 p50 | 1,845.499 ms | 1,486.501 ms | 未改啟動邏輯；不主張此為改善 |
| 暖機後 native resident RSS | 236,560 KiB | 236,392 KiB | Linux，不含 Windows WebView2 |
| 28 個 Persistence integration tests | 12.83 s | 4.20 s | 相同測試；約 67% 降低 |

四個查詢／計算工作負載的回傳 hash 均與基準一致：

- 全查詢 `38b68f0c594d14860812ce9a3cd21472de41b1e5234c98cb09d8e7dc6e710117`
- 雪花 `5bc5b8e2d288fc0b9fa60813e54b13d01d2ac1d7e2d139fca2996a0fd23609e3`
- 裝備選擇 `579f6d5a6d0726c1c82a29f0694bb8a14408c6809ab73c0b024ea98568a9934f`
- Live projection `bed125c88c78cf4799175ff1c05c71d753dad385ba917450d9dd10f5f0592f16`

變更：搜尋排序鍵一次取用而非在每次比較時轉換字串，無完整位置資訊的瀏覽不執行不可能成功的合法性候選判定，物品參考分類不再先做必然被覆蓋的候選選擇；排序、分頁、分類、精確 ID 與合法性判定語義保持。Persistence 測試只共用 `Arc<RuntimeCatalog>` 的不可變資料；每個測試仍獨立建立存檔 service、可修改 alias、檔案與計算 Context。不能把這個測試 fixture 機制加入正式應用程式作全域 singleton。

## 3. 依賴盤點

`cargo tree --locked --target x86_64-pc-windows-msvc --edges normal` 去重後含專案 crate：Core 29、Host 31、Desktop 215；Desktop 加計 build edges 為 229，包含 226 個第三方 name/version。Cargo.lock 的 30、35、393 筆不是實際 Windows 連結庫數，含其他平台與建置用套件。現有授權清單工具的保守 metadata 走訪得到 235 個第三方 name/version，包含上述 226 個；2026-12-30 對 235 個版本批次詢問 OSV，回傳零已知匹配，不代表無漏洞或完整資安審查。

- Core 直接外部依賴六個：serde、serde_json、base64、csv、regex、sha2；各有實際呼叫。Host 額外使用 getrandom（機率工具的系統隨機來源），且直接使用 serde/json、csv、base64。UI 無 npm runtime dependencies。
- Desktop 外部直接依賴 serde/json、Tauri、Tauri dialog、windows-sys；另有 tauri-build 建置依賴。Tauri / WebView2 / native dialog 帶入主要傳遞依賴，不能只因數量多就移除，也沒有 Electron、Python 或大型 GUI framework 的替代需求。
- Windows 解析圖中的多版本包括 base64、getrandom、hashbrown、indexmap、miniz_oxide、syn、windows-link/windows-sys；主要來自不同上游版本約束。Core 與 Host/desktop 鎖定的 proc-macro2、syn patch 版本不一致。先評估 feature/lock 對齊與實際 PE 體積；不盲改 lockfile、不自行替換 WebView2 安全更新或授權資料。
- 保持既有第三方 notices 機制：來源檔、授權聲明、靜態 WebView2 loader 雜湊驗證。OSV 查詢不涵蓋 Windows 系統 WebView2 Runtime 及本機 OS 版本。

## 4. 下一階段優先順序

1. **Native/renderer 資料傳輸**：角色 projection 約 487 KB，`effects` 343,495 bytes、`buffOrder` 124,991 bytes，合計超過 96%。計算本身的 `calculation` 只有 8,419 bytes。應按資料代際快取靜態 buff catalog、按需或差量更新效果詳細欄位，同時計算快照與舊結果隔離。不得用 debounce 隱藏實際效能，也不能讓 tip 轉為即時呼叫 Core。
2. **啟動/RSS**：SourceSnapshot 已共用一次擷取與指紋，仍可逐階段量測 runtime 組裝、名稱/附魔相容索引與查詢工具資料。不得省略完整資料檢核或增加未受控的本機持久快取。評估名稱索引共享及惰性建立冷門工具資料，保持 updater 代際失效正確。
3. **Windows 產物大小**：此輪尚未改 release profile。用同一工具鏈與來源比較原始、strip、thin LTO、codegen-units、`opt-level`；分別驗證 EXE、ZIP、啟動時間與計算吞吐、CI 時間。Linux native harness 的 unstripped 檔為 12,930,152 bytes，strip-all 為 9,884,584 bytes，不能直接推論 Windows Tauri 成品會縮小同等比例。不使用 panic abort 或移除安全功能來換體積。
4. **CI**：基準 Windows Actions `52752311910`：Desktop 770 s，Host tests 436 s（編譯 75 s，Persistence 測試 129.16 s）、cache restore 51 s、release build 207 s。Core 420 s、reference 336 s、evaluation 95 s、loadout-fuzz 173 s，並行關鍵路徑為 Desktop。先比較測試 fixture 共用在 Windows 的實際收益，其餘仍獨立驗證 startup/故障/匯入。再考慮依賴鎖定版本與 CI cache 策略，保留原有 55 份實際舊案與 oracle 精確差分。

本輪不宣稱 Windows GUI 效能已實測；需在同一硬體和資料下比較原始與分支版本後才判定。

## 5. 驗證與分支

Linux release 本輪 Core 202 通過、23 既有 ignored；Host 77 通過、0 失敗。Core / Host Clippy `-D warnings` 與三個 manifest 的 Rust fmt 檢查通過。效能分支新增既有 CI workflow 的分支觸發條件；Windows 五項 CI 與 artifacts 已在效能分支確認（#142）；最終整合保留 baseline 原有 CI 觸發與正式驗證流程。

## 6. 維護性門檻與合法性前置判定消融

優化不得引入第二套領域規則、破壞 DDD 分層或資料契約。每一項改動必須同時提交實測效能與輸出等價證據；只有性能收益、而缺乏正確性證據，不視為完成。

首輪 `311b72a` 增加的 `can_evaluate` 是重複的資格判斷。用同一版本、同一批資料只拿掉此函式，交錯呼叫兩個 release harness，各工作負載暖機 5 次、正式 50 次。208 組請求、522,334 筆完整選擇/分頁回傳值完全相同。

| 工作負載 p50 | 有前置判定 | 無前置判定 |
| --- | ---: | ---: |
| 全物品空白查詢 | 14.996 ms | 15.043 ms |
| 雪花關鍵字 | 72.739 ms | 74.331 ms |
| 含完整職業／部位條件 | 17.842 ms | 19.968 ms |
| 附件全查詢無條件 | 12.659 ms | 13.146 ms |

差距不足以合理化重複領域判定，故移除 `can_evaluate`，恢復唯一資格判定入口。保留排序計算鍵一次、物品參考的直接分類與不可變測試 fixture。上述第一階段紀錄僅作歷史基準，以下直接與未優化 baseline 比較才是最終驗收。

```sh
python rust/desktop/scripts/compare-native.py <baseline-release-harness> <optimized-release-harness>
```

比較兩個 release 的完整搜尋結果及 55 個匿名真實存檔的 native 開檔／完整 projection；後者只排除每次產生的 opaque session ID，不比較實體來源路徑、不容許任何數值誤差。完整輸出一致才算通過。54 份可完整計算，1 份空白；這是 Rust baseline 對 Rust 效能分支，與原 Python 拒絕運算 14 份的舊版差分稽核是不同測試。Frozen oracle 合約不變。

最終候選再直接與 baseline 交錯實測，兩程序同時載入資料，完成所有編譯後重新量測，每組暖機 5 次、正式 30 次：

| 工作負載 | baseline p50 / p95 | 最終 p50 / p95 |
| --- | ---: | ---: |
| 全物品空白 | 160.733 / 219.285 ms | 16.292 / 34.897 ms |
| 雪花 | 74.680 / 122.625 ms | 69.783 / 103.674 ms |
| 全物品含完整職業、部位 | 163.588 / 304.068 ms | 21.453 / 48.193 ms |
| 附件瀏覽 | 155.244 / 182.054 ms | 18.107 / 28.004 ms |

重新測量 208 個搜尋請求，共比對 522,334 筆結果，零差異；55 份 native 開檔和完整 projection，皆零差異（54 份完整、1 份空白）。Core catalog_search 4/4、fmt / Clippy 通過。前置判定消融與最終對照皆不修改 baseline，且不以效能改善為由調整 oracle 或放寬既有驗收契約。

## 7. RRF 跨版本與分層量測

使用使用者私下提供的 10 份真實 RRF（9 份不同內容，另兩份完全相同），不納入 repository。比較 baseline `38a5892` 與 `149aae8` 的原生解碼結果、觀察欄位、匯入 V3、全部重播頁面及計算投影。共 12,592 個封包、86 頁查詢，零差異。10 份皆正常匯入、有原始警告；在獨立的測試 session 模擬接受警告後均能計算。測試沒有自行確認使用者的實際專案、修改錄檔或聲稱預設技能與錄影每次實際傷害均相等；遊戲公式實測仍由既有匿名回歸保障。

| 原生分層中位數（ms） | baseline | 149aae8 |
| --- | ---: | ---: |
| SourceSnapshot 擷取 | 47.783 | 38.798 |
| RuntimeCatalog 組裝 | 1,083.590 | 1,299.378 |
| 完整 Host 資料載入 | 1,191.891 | 1,554.949 |
| RRF 檔案讀取 | 0.105 | 0.108 |
| RRF 解碼 | 0.111 | 0.108 |
| 觀察欄位 | 0.078 | 0.079 |
| RRF → V3 | 7.857 | 7.972 |
| Host 匯入總計 | 7.987 | 8.048 |
| Core facade 計算 | 3.717 | 3.763 |
| Host projection（包含 Core） | 21.616 | 21.838 |
| 投影轉 serde JSON Value | 3.624 | 3.670 |

啟動路徑未改動，1.08–1.30 秒的差距屬不同執行輪次波動，不能推論退化。讀檔與 RRF 解碼不是主要瓶頸；IO 的 RuntimeCatalog 組裝仍值得測各獨立解析階段。個別計算與 Host projection 都是同步、無 GUI 量測；Windows IPC、renderer、WebView2 另測。

```sh
cargo build --locked --release --manifest-path rust/desktop/host-core/Cargo.toml --example rrf_performance_probe
python rust/desktop/scripts/compare-rrf-probe.py <before-probe> <after-probe> <user-supplied-rrf-files...>
```

RRF probe 的原始輸出含私人錄檔資訊；請使用上述 wrapper，僅輸出統計、耗時及差異欄位名，絕不提交原始錄檔或 probe stdout。

## 8. 固定隨機 JSON 效能語料

使用已存在的匿名 `directed_coverage_cases.jsonl`（65 組合法配裝，其中 45 組原始目標套裝），每組以固定 seed `0x20261230215931` 混合案例 ID 與職業；選取合法習得的傷害技能、4–12 個經 Core 驗證的 Buff，再使用 10 個固定敵人。生成時只接受全 10 敵人都可完整計算的配置，絕不修改拒絕的配裝以湊數。65/65 合格，17 職業、32 個技能 ID、161 個 Buff ID，共 650 組。目標設定透過正式 UI 的 `applyMonsterSnapshot` 轉為真實存檔格式，以避免測試工具重寫一套對應邏輯。這是既有隨機配裝語料的可重現擴充，非重建凍結 Python oracle。

```sh
cargo build --locked --release --manifest-path rust/desktop/host-core/Cargo.toml --example json_performance_probe
<probe> generate <absolute-data-dir> < rust/fixtures/directed_coverage_cases.jsonl | node rust/desktop/scripts/benchmark-corpus-targets.js > corpus.jsonl
python rust/desktop/scripts/benchmark-project-corpus.py <baseline-probe> corpus.jsonl --after <optimized-probe>
```

固定語料 SHA-256：`e335cb93afd9a9536085a55dd79e755c6e9e72b908590c73924c65cc70a84ca5`。將已生成的同一份 JSONL 傳給各版 probe，排除每版重新抽樣的差異。所有 Core／Host 完整 DTO（包括數字型別）按案例標識作 canonical JSON SHA-256，比對全部 650 筆。CPU、RAM、資料量或未經 GUI 的結果，均不混同真實桌面渲染測試。

## 9. Host 投影單次建構

`ro-host-core/status_projection::project_resolved` 原先無條件建立 unresolved BuffOrder，成功計算後再建立含 auxiliary evidence 的完整 BuffOrder；兩次皆組裝 UI 顯示用效果。改為先取得原有計算結果（含原 status-only fallback 和原錯誤序列），僅呼叫一次既有 BuffOrder 投影；未解析或失敗時維持舊 unresolved output。沒有跨層共享狀態、靜態快取、類別規則複製、公開介面、公式、資料或安全權限改動。

| 中位數（650 情境） | 38a5892 | 149aae8 | Host 去重 |
| --- | ---: | ---: | ---: |
| Native JSON 解碼 | 0.054 ms | 0.056 ms | 0.061 ms |
| Core facade | 1.213 ms | 1.270 ms | 1.332 ms |
| Host projection（含 Core） | 16.895 ms | 17.139 ms | 10.559 ms |
| Wire JSON 序列化 | 0.362 ms | 0.356 ms | 0.363 ms |
| Host projection p95 | 24.001 ms | 22.241 ms | 14.350 ms |
| 回傳 bytes p50 | 224,506 | 224,506 | 224,506 |

Host projection 中位數減少約 38%，650 組全部 complete，baseline、第一版、去重版的完整結果均相同。RRF 10 份完整 DTO 也零差異（Host 投影 21.838 → 13.833 ms；警告未確認狀態 22.105 → 14.041 ms）。既有 55 份真實 JSON、208 搜尋請求／522,334 筆回傳結果重新比對無差異（54 完整、1 空白）。保持原 frozen oracle 精確規則與原授權／資料邊界。

下一步若評估多執行緒，優先針對啟動的獨立解析階段測量，先確認耗時分布與依賴 DAG，再採有限 scoped workers、固定錯誤順序和不可變 Catalog 組裝；比較啟動、峰值 RSS、完整資料／診斷輸出，勿為了 10 ms 的單次投影切碎同步計算或新增 runtime 依賴。

Host 去重版的本地 fmt、Clippy（all targets，-D warnings）、77 項 Host 測試全部通過。上述兩組比較 wrapper 已用小規模輸入重跑驗證。效能工具全部位於開發/測試入口，正式 Desktop 不連結它們；RRF 樣本、生成 corpus 與原始投影輸出均保持在 repo 外。

## 10. 啟動路徑：有限並行、同一不可變來源

本輪以 `de51732`（已通過 Windows Actions #141）為對照，目標是開啟至可操作的等待時間；不動公式、查詢資格、既有資料格式或 IPC 契約。

- 臨時逐階段剖析發現 ItemInfo 解析約 446 ms、EquipmentProperties／自訂規則解析約 452 ms、附魔表解析約 85 ms、部位規則組裝約 524 ms；這是同一輪量測，非各階段固定成本。
- ItemInfo、裝備效果及附魔表的解析互不依賴，共用已驗證的不可變 `SourceSnapshot`，最多以主執行緒加兩個 scoped worker 執行。依 CPU 可用量限制並行數；作業系統無法建立 worker 時，同一解析器同步執行。仍依原先順序收取 Result，保留失敗優先順序；部位規則組裝等依賴階段不拆開。
- Tauri setup 提早排入同一 native 初始化工作，與 renderer 啟動重疊。首次 `host_status` 仍等待原本的啟動鎖；不宣告半套 catalog ready，不新增快取，不縮減完整校驗，不走 renderer 提供的路徑。選擇資料目錄與既有原子化服務安裝規則不變。
- 新增純 native `startup_performance_probe` 和跨平台 `benchmark-startup.py`。交替啟動新舊原生程式各 7 次，同一資料及不存在的隔離 overlay；比較來源指紋、完整缺漏診斷、catalog readiness、技能與怪物計數的 SHA-256。Linux 以 wait4 取得各程序峰值 RSS。程序重啟不保證 OS 冷磁碟快取。

| 指標 | 前 | 後 |
| --- | ---: | ---: |
| native 載入 p50 | 1,587.642 ms | 1,196.253 ms |
| native 載入 p95 | 1,906.725 ms | 1,430.268 ms |
| 程序總時間 p50 | 1,774.460 ms | 1,417.963 ms |
| 程序總時間 p95 | 2,180.009 ms | 1,662.098 ms |
| 峰值 RSS p50 | 246.93 MiB | 258.13 MiB |
| 峰值 RSS p95 | 247.01 MiB | 258.26 MiB |

原生載入 p50 減少約 24.7%，峰值 RSS 增加約 11.2 MiB。CPU affinity 限縮為 1、2、3 核心時，相同來源的 readiness 與診斷 SHA-256 完全一致；單核會走同步路徑。另以三組損壞來源檔案的臨時資料目錄比對，兩版本皆拒絕載入且錯誤文字完全一致。以上為 Linux release、同一工具鏈與資料，不包含 Windows WebView2 建立、前端繪製、IPC 或使用者 workspace recovery，不能用來宣稱實機整體快 25%。

原有 650 組隨機配裝、55 份匿名真實專案、208 組查詢（522,334 筆）、10 份 RRF（12,592 封包、86 頁）依舊使用完整 JSON 精確差分。保留既有診斷與明確的 1 份空白專案，不提交私有原始 RRF。本輪 Core 202 通過／23 預設 ignored、Host 78 通過（含新增固定啟動 recovery 傷害驗證）、UI 228 通過；fmt 與 release Clippy（all targets，-D warnings）皆通過。Windows 五項標準 CI 通過；實際啟動與 WebView2 時間須以 Windows 實機驗收為準。

```sh
cargo build --locked --release --manifest-path rust/desktop/host-core/Cargo.toml --example startup_performance_probe
python rust/desktop/scripts/benchmark-startup.py <before-probe> <after-probe> --rounds 7
```

### 三版原生對照及 Windows 端到端的驗收定義

實機反映 #141 的視窗先顯示但首次傷害較慢，因此加入真正 baseline `38a5892`，同一資料三個 release 程序輪流啟動各 9 次，原生載入 p50 分別為 2,091.488、2,121.049、1,661.618 ms；p95 為 3,473.431、2,940.580、2,966.589 ms。三版 readiness 與診斷完全相同。#141 的正式差異只在 catalog search 與 Host 投影，不移除原有預載或持久快取。上述數字為另一次原生量測，整體負載與前七輪不同；不視為 Windows 畫面時間。

效能分支 #142 的額外 Windows CI UI Automation 量測在 30 秒內未偵測到正確總傷害 13,165,940（首個視窗約 116 ms）；五項標準 CI 皆成功，但額外量測不能作為端到端通過或退化的證據。Windows 實機驗收以第一筆正確計算結果可見為完成條件，使用者於 2026-12-31 確認體感差異不大，因此停止進一步效能優化。整合時保留已驗證的產品變更、匿名 recovery fixture 及可重現的手動量測工具；移除不可靠的 CI 專用量測步驟與 wrapper，恢復 baseline 原有 workflow。

在自己的 Windows 實機上可使用已保留傷害分頁、同配裝與已知正確總傷害的 normal workspace，各版本都關閉後分別執行以下 developer script。它不修改專案或關閉應用程式：

```powershell
.\rust\desktop\scripts\measure-desktop-startup.ps1 -Executable 'C:\RO\ROItemSearchApp.exe' -ExpectedTotal '1,157,596,454'
```

### 前端預組裝評估

主頁靜態依賴共 98 個 JS 模組，總原始內容 696,243 bytes；獨立試作的 esbuild ESM bundle 為 766,632 bytes，minified bundle 為 520,562 bytes（未計壓縮；一個主要 JS 檔案）。原始碼可保留既有模組分層，技術上不需要 WebAssembly。測試環境無可用本機 Chromium，下載測試 browser 遇到伺服器拒絕，雲端 browser 也無法連接工作區 loopback。未取得可比的實際 renderer 啟動時間，**因此本輪不導入 bundler、沒有新增任何產品或開發依賴，也不宣稱 JS 為瓶頸**。實機驗收差異不大，本輪不再進一步修改 JS 組裝方式。

## 2026-12-31 依賴更新與 CI 實測

基準：`cc70a4f826e0d0542ac150477bfbf59308d461af`（Windows Actions #153）。

- 直接依賴：serde_json 1.0.157 → 1.0.158、base64 0.22.1 → 0.23.1、getrandom 0.3.4 → 0.4.4、windows-sys 0.61.2 → 0.101.0。其餘七個直接依賴維持當日最新穩定版。三份 lockfile 由 Cargo 解析最新相容間接依賴，共同套件版本差異已對齊；上游仍要求舊的非相容版本時保留，不強行覆寫。
- Cargo.lock 筆數 Core 30 → 30、Host 35 → 33、Desktop 393 → 386；含各平台及建置依賴，不是 Windows 實際連結數量。授權封裝保守走訪 235 → 234 個第三方版本；15 個新解析版本批次 OSV 查詢無已知匹配（非完整資安保證）。
- 55 份匿名 JSON（54 可計算、1 空白）及 9 份真實 RRF（10,001 packets、76 pages）前後完整輸出相同；外部資料 SHA256 清單相同。私有 RRF 未入 repo。Windows 原生 monster API 模組以 x86_64-pc-windows-msvc 編譯型別檢查通過；完整 Tauri 交叉檢查僅因 Linux 未提供 llvm-rc 停止，仍須 Windows Actions 驗證。凍結 Python oracle、資料與計算程式不修改。
- #153 Desktop Host test 397 秒（編譯 84 秒、測試約 313 秒），兩個 Clippy 約 51 秒，release build 238 秒，Desktop cache 還原約 38 秒。測試預設在各 integration binary 內並行，但 binary 之間依序執行；以 Linux 固定四核、同四個 Host integration binaries 實測串行 55.65 秒、四個 worker 並行 19.30 秒，測試結果完全一致。新增同一個 CI 標準函式庫 runner：Cargo 一次編譯全部 libtest binaries，每個 process 各使用一個測試 thread，最多四個 process，仍單獨執行 doctests；不變更測試 profile、忽略清單或 coverage。先不更動彼此依賴的 Python reference 步驟。不同 profile/feature graph 的編譯本來不能全部共用。Desktop 既有 cache key 不含程式來源，命中即不更新，#153 還原的快取建立於 12/29；本輪將 Desktop cache 改為依來源分代、同工具鏈相容 cache fallback，清理涵蓋舊／新 key 且維持兩代；Core、reference、evaluation 與 fuzz 也允許同一工具鏈及 job 跨 lockfile fallback。Cargo 仍自行驗證 fingerprints，不增加 Runner 數。

- 本機原測試入口與新 CI runner 均通過 Core 219（24 ignored）及 Host 90（0 ignored），doctests 均執行；串行各 binary 測試秒數合計 Core 239.08／Host 276.06，新 runner 的 binary wall time 為 120.33／157.51 秒。兩組完整測試於不同並行負載下量測，僅作方向性參考；以 Windows #153 與後續同條件 log 確認 CI 實際耗時。另驗證編譯失敗、測試執行檔非零退出會阻擋成功，以及重複 Cargo artifact 不會重跑測試。
