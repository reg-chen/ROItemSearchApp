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
