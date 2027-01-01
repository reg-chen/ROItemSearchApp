# ROItemSearchApp Rust 測試版

以台服 RO 為目標的獨立 Rust Core 與 Tauri 桌面工具，保留原作者的角色配裝、查詢與計算成果。這是重構測試分支，非正式 release。原版 Python 介紹及更新紀錄保留在 [根目錄 README](../README.md) 與 [CHANGELOG](../CHANGELOG.md)。

## 使用與建置

Windows 測試包見本分支的 [GitHub Actions](https://github.com/reg-chen/ROItemSearchApp/actions/workflows/rust-baseline.yml)。下載完整 Windows x64 artifact，解壓至新資料夾，保留 EXE、WebView2Loader.dll 與 data/ 相對位置。需要 Windows WebView2 Runtime；不需 Python。預設使用隨附可驗證的本機快照；原生 updater 僅在手動開啟或啟用主程式自動檢查偏好後連線，測試資料暫指向 rust-baseline，正式 release 尚未指定。

- 工作區保留三欄、整體版面可移動、拖曳分頁、多專案、復原／重做；JSON、PNG、RRF 匯入及 ROC 匯出以穩定 ID 與嚴格／強制模式區分。
- 自訂主題分介面與 PNG，各語意色票共用，原始 RO 色碼及 OS 外觀不是寫死的主題；技能表的延遲提示預設關閉、記憶勾選；偏好設定可全選或逐組關閉各視窗提示。
- 選用技能圖示：自行提供且有權使用之 PNG，存於 EXE 同層 `data/skill-icons/<SkillID>.png`；數字 ID 依官方 skillneme.csv，尺寸 1–256 px、檔案最多 64 KiB。無法確認或解碼失敗只顯示名稱，不下載、不散布圖示。重新開啟技能表即可讀取。

在 repo 根目錄使用鎖定依賴：
```sh
cargo fmt --manifest-path rust/Cargo.toml --check
cargo clippy --locked --manifest-path rust/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path rust/Cargo.toml
cargo test --locked --manifest-path rust/desktop/host-core/Cargo.toml
npm --prefix rust/desktop test
```

Windows 本機執行／建置：
```sh
cargo run --locked --manifest-path rust/desktop/src-tauri/Cargo.toml
cargo build --locked --release --manifest-path rust/desktop/src-tauri/Cargo.toml
```

Python 僅限固定 oracle、資料檢驗與打包開發工具；靜態預覽不提供假 backend。完整 CI 保留 Core、Host、reference、evaluation、loadout-fuzz 及 Windows portable build，依 [workflow](../.github/workflows/rust-baseline.yml)。

## 維護文件

| 文件 | 用途 |
| --- | --- |
| [TECHNICAL_OVERVIEW](TECHNICAL_OVERVIEW.md) | Rust 架構、Core 契約、IPC、UI 與工具；維護者先讀 |
| [UPDATER](UPDATER.md) | 原作者資料格式、版本、來源與更新相依 |
| [COMPATIBILITY](COMPATIBILITY.md) | JSON、PNG、ROC、RRF、單裝備與技能配置 |
| [LEGACY_SOURCE_EVIDENCE](LEGACY_SOURCE_EVIDENCE.md) | 公式、來源驗證及未確認的領域限制 |
| [VALIDATION](VALIDATION.md) | 凍結基準、回歸、測試命令及驗收 |
| [PERFORMANCE_AUDIT](PERFORMANCE_AUDIT.md) | 實測效能、重現方法與 CI 資源策略 |

授權依原專案 GPL v3；遊戲及第三方資產權利不變。實際遊戲結果以伺服器為準，不自行推測缺漏效果。
