# ROItemSearchApp Rust desktop
The main window preserves the frozen application's three-pane workflow and menu structure:
File / Tools / Settings / Update / calculation history / Debug at left, theme and history at right; project list and add/duplicate/reset below; character stats, equipment and buffs on the left; contextual equipment search, function inputs and triggers in the center; current item, sets, total effects, damage and defense on the right. Panes and tabs can be resized/moved; themes and locale are independent of project data.

## Portable test build
Extract the whole package. Keep the EXE, WebView2Loader.dll and data/ together. The package's data is the source snapshot, not a network download. The native shell auto-loads fixed source inputs adjacent to the executable, or the user can select an alternate data directory. The Windows WebView2 Runtime must be installed. No native updater is implemented. Optional local skill icons are not distributed; when supplied in data/skill-icons/<SkillID>.png, missing icons fall back to skill names.

## Real IO and catalog workflows
- New, Open JSON/PNG, Save, Save As, duplicate, close. Rust owns native file dialogs, reads/writes, validation and opaque sessions; an explicitly opened, safely representable JSON project may be saved in place as v3. The native host checks that the original bytes are unchanged and refuses unsafe conversion. Opening or closing never changes the source. Save As offers JSON or PNG in the native chooser. PNG uses actual current calculation and a bounded local report with canonical V3 metadata; incomplete results are labelled. The classic, Landgris-style and wide layouts can include a user-provided cover, or a custom cover alone can be saved without damage. Independent PNG export preserves the current save destination and dirty state. Save Current preserves the original matching JSON/PNG format with a source-byte guard. Save As leaves legacy sources untouched; duplicated sessions require Save As.
- Equipment name and socket fields activate the relevant contextual search. No manual query-category selector. The combined attachment search returns actual card/enchant identities and eligibility. Search-all is an editor preference, **not** a loophole granting placement or execution. Selecting a result requires explicit Apply; no translated labels are identifiers. Refine/grade inputs survive equipment changes.
- Per-slot presets: original shared equip_presets directory beside the executable, named save and slot-scoped load/delete list. New files use `<preset_name>.<slot_code>.json` (for example `123.headgear_upper.json`) and stable-ID JSON content. Slot codes derive from official English equipment labels and are fixed project identifiers, not localized display strings or claims about unpublished client constants. Original part-prefixed files remain discoverable for compatibility only. When both share a name, the canonical file takes precedence. Explicitly saving a matching legacy preset writes and verifies the canonical v1 file first, then removes only the corresponding unchanged legacy file. Renaming a loaded legacy preset requires explicit confirmation. Reading and cancelled or failed writes never remove the source. Explicit deletion removes only the currently selected file. Names cannot contain dots and are validated single path components, and replacement/deletion require confirmation. No other equipment slot is changed by a preset load.
- Current learned skill levels, attack skill and level, rune/pet settings, buff and attack trigger selections, custom formula and supported combat settings persist in v3. Native source catalog validates identities/ranges and retains unknown original fields.
- Actual read-only query tools and replay viewer use the canonical Rust catalog and replay service. Formula editor stores a separate validated custom-rule overlay without changing official data.

## Computation and explicit limits

Live effects, character status, damage, incoming reduction, rotation,
comparison and ROC export all consume the canonical typed Core facade. The
skill tree uses the Core allocation/legality rules. User-specific skill
formula overlays use structured editing controls and Core-only compilation;
official data remains unchanged. Stable numeric identities and exact integer
display values are retained across IPC. The RRF viewer and RRF project
import preserve original observations and distinguish partial/unreviewed
evidence; complete-only exports reject unresolved numeric input.

Unverified attachments, ambiguous source data and unsupported fields stay
preserved and explicitly inactive or partial. No fake numeric damage or
parallel JS game engine is used. Update mechanism and HTTP service are not
implemented. See [IPC_CONTRACT.md](IPC_CONTRACT.md),
[PARITY_CHECKLIST.md](PARITY_CHECKLIST.md) and the shared
[calculation contract](../CORE_CALCULATION_CONTRACT.md).

## Development
```sh
npm --prefix rust/desktop test
cargo test --locked --manifest-path rust/desktop/host-core/Cargo.toml
cargo check --locked --manifest-path rust/desktop/src-tauri/Cargo.toml
cargo run --locked --manifest-path rust/desktop/src-tauri/Cargo.toml
```
A static-file preview can be run with `python -m http.server 8765 --bind 127.0.0.1 --directory rust/desktop/ui`; it does not simulate a backend. The portable integration harness accepts test-owned fixture/file paths on the command line and drives the same Rust services via line-delimited JSON for actual browser tests. Those paths do not exist in the Windows IPC interface.

Frontend: state/ holds pure UI state; adapters/ holds the typed invocation map; views/ holds rendering and independent tool controls; presentation/ holds palette, localization and original workspace styles. No calculation logic is implemented in the renderer.

### Batch legacy JSON migration

The Tools menu offers a native folder chooser for complete projects or single-equipment/category presets. The preview scans only the selected directory, never writes, and lists ready, skipped and blocked entries. Explicit confirmation converts each ready project in place to V3; presets are saved to the canonical name and the original is retired only after the new file is committed. Files changed after preview, conflicting targets and unsupported data remain untouched. Equipment preview uses the current character's job and level. Each file is revalidated at execution; a failure does not stop other valid entries.

### 自訂主題與 PNG 色票
原有六個 `skins/*.json` 與 12 個明／暗基礎色維持原格式。新版自訂主題可選擇介面五組共 38 個語意色票及 PNG 四種獨立版型；額外欄位皆為可選覆寫，舊主題自動套用預設。介面色票由 `ui/state/theme-colors.js` 註冊，在 `theme-model.js` 解析為 CSS token；`npm run prepare-skins` 同步產生啟動畫面的 Fluent CSS 預設值，禁止各視窗另設固定色碼。HP/SP 的底色、文字、強調線共用基本色票，只有填色可個別設定；時間軸與主視窗的延遲、ASPD 共用語意顏色。圖表同樣使用共用 token，Canvas 在主題切換時重繪。自訂選色使用共用圓角 HSV 取色器／HEX 輸入，不依賴原生色彩彈窗。

PNG 色票以 `png.classic`、`png.compact`、`png.wide`、`png.skills` 儲存於自訂主題，與 UI 明暗分開；三種報表保留原版預設，技能樹 PNG 未覆寫時沿用介面色票。報表漸層各色階可獨立修改，合併角色圖片時沿用同一份已解析色票。原始 RO 文字色碼、使用者提供的圖片像素及 OS 原生外觀不是 UI 寫死色彩；不改變其來源資料。內建自動前景保留對比保護，使用者明確覆寫則使用其選擇。主題不進入 Core 或專案檔。

### 技能表官方延遲

所有 Tooltip 預設顯示；偏好設定統一提供「關閉全域提示」及主畫面、技能表、物品查詢、敵方編輯、其他工具（含圖表）分組勾選。總開關全選或全取消，部分勾選時顯示半勾選，所有分組以同一組本機偏好原子保存。技能表首次開啟預設不顯示延遲，並記憶上次勾選狀態。勾選「顯示延遲」後，滑鼠移至任意技能卡片位置時，主 Tooltip 旁同步顯示獨立延遲 Tooltip（空間不足則上下排列），可檢視固詠、變詠、共通延遲、技能冷卻，單位秒；相同相鄰等級合併顯示。主說明保持不變，兩個 Tooltip 同步開關；超出可用高度時可捲動，空白提示不佔據版面。沿用 Core 已載入的 `skilldelaylist.lua` 與 `SkillTimingBase::at_level`，不重新讀檔或發 IPC 查詢，不套用角色加成；來源缺漏不偽造零值。非本職技能紀錄仍保留且不計入本職點數，只移除冗餘狀態提示。

### 工作區更新邊界

專案操作、復原／重做、附魔與詞綴回寫共用 `refreshProject`。依草稿實際變更透過 `affectedDraftTabs` 決定需重建的可見頁籤；數值投影仍依 Host session／draft key 驗證後原位更新。Ctrl+S 未改資料時不重建三欄、不清除焦點或捲動；改變 native session 時仍會向 Core 取得新計算結果。專案列保留原 DOM，詠唱模式與原始效果區獨立刷新。全工作區重建保留給初始載入、切換專案／語系與資料目錄等結構變更。
