# 效能、依賴與 CI 資源實證

記錄 2026-12-30～31 已完成的原生量測與驗收，非目前版本每次執行的延遲保證。前後版本以當時相同資料／輸入的 release harness 比較；歷史縮寫是原量測快照識別，不是整理後分支的 HEAD。固定結果與可重現工具保留，沒有因效能修改公式或放寬凍結 oracle。

優化門檻：先分層量測、證明瓶頸；比較完整輸出與診斷，不新增第二套領域規則，不破壞 DDD／原子狀態／安全限制。Windows 啟動完成必須第一筆正確傷害顯示，不以第一個視窗出現代替。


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

## 查詢與合法性

排序鍵只計算一次、物品參考直接分類、不可變測試 fixture 共享。同一 28 項 Persistence integration tests 12.83→4.20 秒（4 threads，不含首次編譯）。重複 `can_evaluate` 前置判定的收益不足，已移除以保留唯一合法性入口。

最終候選再直接與 baseline 交錯實測，兩程序同時載入資料，完成所有編譯後重新量測，每組暖機 5 次、正式 30 次：

| 工作負載 | baseline p50 / p95 | 最終 p50 / p95 |
| --- | ---: | ---: |
| 全物品空白 | 160.733 / 219.285 ms | 16.292 / 34.897 ms |
| 雪花 | 74.680 / 122.625 ms | 69.783 / 103.674 ms |
| 全物品含完整職業、部位 | 163.588 / 304.068 ms | 21.453 / 48.193 ms |
| 附件瀏覽 | 155.244 / 182.054 ms | 18.107 / 28.004 ms |

重新測量 208 個搜尋請求，共比對 522,334 筆結果，零差異；55 份 native 開檔和完整 projection，皆零差異（54 份完整、1 份空白）。Core catalog_search 4/4、fmt / Clippy 通過。前置判定消融與最終對照皆不修改 baseline，且不以效能改善為由調整 oracle 或放寬既有驗收契約。

## 7. RRF 跨版本與分層量測

使用使用者私下提供的 10 份真實 RRF（9 份不同內容，另兩份完全相同），不納入 repository。比較未優化與第一候選版本 的原生解碼結果、觀察欄位、匯入 V3、全部重播頁面及計算投影。共 12,592 個封包、86 頁查詢，零差異。10 份皆正常匯入、有原始警告；在獨立的測試 session 模擬接受警告後均能計算。測試沒有自行確認使用者的實際專案、修改錄檔或聲稱預設技能與錄影每次實際傷害均相等；遊戲公式實測仍由既有匿名回歸保障。

| 原生分層中位數（ms） | 未優化 | 第一候選 |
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

| 中位數（650 情境） | 未優化 | 第一候選 | Host 去重 |
| --- | ---: | ---: | ---: |
| Native JSON 解碼 | 0.054 ms | 0.056 ms | 0.061 ms |
| Core facade | 1.213 ms | 1.270 ms | 1.332 ms |
| Host projection（含 Core） | 16.895 ms | 17.139 ms | 10.559 ms |
| Wire JSON 序列化 | 0.362 ms | 0.356 ms | 0.363 ms |
| Host projection p95 | 24.001 ms | 22.241 ms | 14.350 ms |
| 回傳 bytes p50 | 224,506 | 224,506 | 224,506 |

Host projection 中位數減少約 38%，650 組全部 complete，baseline、第一版、去重版的完整結果均相同。RRF 10 份完整 DTO 也零差異（Host 投影 21.838 → 13.833 ms；警告未確認狀態 22.105 → 14.041 ms）。既有 55 份真實 JSON、208 搜尋請求／522,334 筆回傳結果重新比對無差異（54 完整、1 空白）。保持原 frozen oracle 精確規則與原授權／資料邊界。

## 10. 啟動路徑：有限並行、同一不可變來源

當時 2026-12-30 的比較快照（Windows Actions #141）為對照，目標是開啟至可操作的等待時間；不動公式、查詢資格、既有資料格式或 IPC 契約。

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

實機反映 #141 的視窗先顯示但首次傷害較慢，因此加入真正 未優化 baseline，同一資料三個 release 程序輪流啟動各 9 次，原生載入 p50 分別為 2,091.488、2,121.049、1,661.618 ms；p95 為 3,473.431、2,940.580、2,966.589 ms。三版 readiness 與診斷完全相同。#141 的正式差異只在 catalog search 與 Host 投影，不移除原有預載或持久快取。上述數字為另一次原生量測，整體負載與前七輪不同；不視為 Windows 畫面時間。

效能分支 #142 的額外 Windows CI UI Automation 量測在 30 秒內未偵測到正確總傷害 13,165,940（首個視窗約 116 ms）；五項標準 CI 皆成功，但額外量測不能作為端到端通過或退化的證據。Windows 實機驗收以第一筆正確計算結果可見為完成條件，使用者於 2026-12-31 確認體感差異不大，因此停止進一步效能優化。整合時保留已驗證的產品變更、匿名 recovery fixture 及可重現的手動量測工具；移除不可靠的 CI 專用量測步驟與 wrapper，恢復 baseline 原有 workflow。

在自己的 Windows 實機上可使用已保留傷害分頁、同配裝與已知正確總傷害的 normal workspace，各版本都關閉後分別執行以下 developer script。它不修改專案或關閉應用程式：

```powershell
.\rust\desktop\scripts\measure-desktop-startup.ps1 -Executable 'C:\RO\ROItemSearchApp.exe' -ExpectedTotal '1,157,596,454'
```

## 依賴與 CI 政策

2026-12-31 依賴更新調整 serde_json 1.0.158、base64 0.23.1、getrandom 0.4.4、windows-sys 0.101.0；以 Cargo.lock 為可重現來源。當次 Core 30、Host 33、Desktop 386 筆 lock entries（含非 Windows 及建置依賴），第三方 notices 共 234 個版本。15 個新解析版本 OSV 查詢無已知匹配，不是永久無漏洞保證。Core 不依賴 Tauri 或 Python；Tauri／WebView2 為桌面主要傳遞依賴，UI 無 npm runtime 依賴。禁止為縮檔移除安全、診斷或授權。

同四個 Host integration binaries、固定四核心比較：串行 55.65 s、最多四個 process 19.30 s，結果完全一致。CI runner 用 Cargo 一次編譯同 profile/feature 的全部 test binary，有限並行，每個 child 單 thread；doctest 單獨執行，Clippy 與 release profile 依 Cargo 契約。不可把不同 profile 的編譯誤當成可共用。

現行 workflow 以相容鎖定依賴為 cache key，僅保留編譯依賴與必要 Cargo 來源，不整份 cache 專案 target 或測試結果；每 job 一代，清除舊 branch 與失效世代，Core、Host、Desktop 不跨不相容 graph 共享。Python 固定參考及輸入以來源 identity/hash 校驗，不重新生成同一 oracle。一般 artifact／隨機 fuzz 7 天，Windows desktop 測試包最多 90 天並保留最新三個成功版本；維持有限清理，不刪使用者永久回歸、原 repo fixtures、Actions run 或 log。以實際 [workflow](../.github/workflows/rust-baseline.yml) 及 [清理程式](../.github/scripts/prune-rust-storage.py) 為準。

整合驗證：固定 650 個合法隨機設定、55 份匿名 JSON、208 組查詢（522,334 筆）及 10 份 RRF 的正式投影逐欄相同；固定 Python oracle 不變。2026-12-31 Windows 實機使用者確認啟動體感差異不大，停止進一步效能優化；不導入 bundler／WASM，也不以試驗資料主張 renderer 為瓶頸。
