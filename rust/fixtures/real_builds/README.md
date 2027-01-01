# 匿名化真實角色 JSON

固定基準見 `../../BASELINE`；`manifest.json` 記錄本次 55 份匿名化 legacy build 的分類。匿名檔名由清理後的遊戲資料排序產生，與原始檔名、來源檔案排序和帳號無關。

- 40 份：凍結版可算出傷害。
- 14 份：凍結版裝備部位驗證拒絕，保留作為讀檔及驗證案例；未判斷遊戲實際合法性。
- 1 份：無傷害結果。

準備階段保留白名單遊戲資料、經審核的數字 Lua 指令與公式；取出自由文字及魔物資料中的顯示名稱，比對去敏前後素質、狀態、防具精煉、數值效果序列、套裝、傷害結果或原版部位拒絕。原始 59 份中的 3 份無法確認物品名稱，另 1 份清理後數值效果字典不同，均未收錄。未確認的多候選名稱不自行指定 ID。配裝組合仍可能獨特，不保證不可再識別。

在 repo 根目錄以凍結 Python 執行：

```sh
python rust/real_build_reference.py /path/to/frozen-checkout
```

輸出 `rust/target/reference/real-builds.json`，做完整 Rust 角色計算接線後的 differential test 基準。原始 ZIP 不需提供給 CI，不可提交或放入 artifacts。
