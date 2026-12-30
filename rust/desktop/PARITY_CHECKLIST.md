# Frozen original desktop workflow acceptance

Source of truth: frozen `ItemSearchApp.py`, `enchant.py`, `lapine_upgrade.py`,
`reform_viewer.py`, `rune_material_dialog.py` and the original app UI.
No changes to source damage formulas or frozen oracle outputs.

| Original surface | Current behavior / validation |
| --- | --- |
| Top menu/appearance and project tabs | Same ordered menu groups, themes and Undo/Redo in top-right, project controls below. Actual native open/save-as/save-current/duplicate/close, legacy JSON migrates in place only on explicit Save Current; Save As preserves source; PNG export preserves the active source and dirty state; guarded PNG Save Current preserves the opened PNG format and embeds canonical V3. |
| Character pane | Base/job fields, actual stat/trait allocation points from frozen reference, skill table, HPSP and controls; distinct aligned job/equipment/other/total columns, real Core stat projection, partial warnings. Narrow dark/light viewport geometry checked. |
| Equipment pane | Original per-slot preset strip, name/clear/refine/grade/socket controls; rune/pet/skill same compact preset row and real categorized IO, original shared equip_presets directory and per-slot manager, legacy name prefixes accepted for reads; explicit legacy saves atomically write stable English slot-code filenames and numeric IDs before retiring only the matching old file. Rune groups and pet intimacy dropdowns. |
| Equipment lookup | Clicking occupied field selects complete correct context, clears keyword, preselects existing result. All-items checkbox browses full source (does not bypass legality), actual apply and clear; one editable selection. Rich text uses safe DOM-only RO format decoder. |
| Function command editor | Actual original 88 function entries and typed controls, native generation/parser preview, explicit apply; actual skill filter and variable assignment; malformed source rejected. Original hidden condition controls stay hidden. |
| Buff/trigger tabs | Actual source metadata and persisted native selections, original learned/equipment/profession/special/other ordering (reusable Core query returning priority and regular blocks) and separator, existing Core used where available. |
| Left-bottom status | Actual Core no-cast, fixed/variable casting, global delay, skill cooldown and ASPD projection with original nonzero bar tracks and text modes. Unavailable data explicitly marked. |
| Current equipment effects | Evaluated Core item invocation for the selected field and read-only candidate preview using temporary draft. No raw Lua substituted for effects. |
| Set / total effects | Existing native combo/total aggregate, human-readable exact numeric values, authoritative member names for set sources, search and typed physical/magic filters. Partial evaluation explicitly flagged. |
| Damage skill dropdown | Original official job-prefix+Slv damage list only; observed actual levels restricted to same IDs; exact-pair dedup; editable skill level updates on selection. Skill tree shows all actual learned IDs and real names where available. Source formula and editable override, hit-count / skill-percent fields, conditional weight fields, comparison controls, ten original modifiers, target and damage multiplier controls. Core evaluated damage, defense, hit count and skill multiplier are connected; unresolved inputs and partial calculation are disclosed. |
| Enchant tool | Real independent native window, original contextual target and socket routes, compact visible material/reset tables, exact direct regular/perfect/upgrade output applied to originating project. Existing Core random/upgrade selection uses OS randomness, scoped result only; menu context supports valid originating equipment sockets. |
| Additional ability enchant tool | Actual original group/EnumVAR and profile editor, group/within rates, explicit overflow/delete confirmation, real native preview and roll, atomic AppData overlay, scoped note update; cancel no write; reload exact source. |
| Reform / rune materials tools | Native independent lookup windows, actual source rows/materials, safe RO rich text including theme-aware reset. |
| Replay | Real native file reader/query/view, bounded incremental refresh, RRF-to-project import with retained evidence and explicit review. |
| Remaining explicit boundaries | Native updater and HTTP service, source-specific missing or ambiguous observations, unsupported optional replay viewer integrations, real Windows window/dialog acceptance. No synthetic damage or silent data guesses. |

The portable Chromium/Host harness and Node tests support regression checks;
platform-only dialog/window events in the harness are simulated. Actual Windows
x64 builds run in CI; OS-level WebView2 rendering/focus and all native paths
still require Windows acceptance. Workspace confirmation and information prompts use the same compact rounded
modal and blurred backdrop in their originating renderer; independent tools
remain native windows. The OS message box is not used. Shared hover tips
anchor beside the pointer and reverse placement at viewport boundaries. The original full executable is not replaced by this test package
without user testing.


## Detailed damage and target regression checklist

Frozen source: `ItemSearchApp.py` 16647–17370 (editor), 8880–8937
(Betelgeuse), 9838–9950 (damage-type inputs), 14542–14782 (project state).

- Default maximum and actually learned attack-skill groups use stable IDs; select
  the first available skill when no explicit choice exists. Level is editable.
  Source formula/actual hit count is presented, and a project override is retained
  when only level changes; changing skill resets the previous override.
- Attack element may be manual or source-derived; conditional weapon/shield/cart
  weights, the ten special modifiers, target multiplier and special Betelgeuse
  controls retain the original intent. Domain semantics belong to Core.
- Size, race, property/level, class, DEF/MDEF/RES/MRES and optional raw LUK/FLEE/
  required CRI are shared through the enemy editor. A partial API response does
  not invent missing stats or imply a verified official target.
- Comparison retains the original snapshot/manual/continuous behavior and adds
  same-skill synchronization; preserve actual min/max fluctuation. Defense
  comparison has its own immutable baseline. Damage and defense UI/text reports
  share the native result and diagnostics; displayed labels never become keys.
- Character, timing and rotation projections use the same Core result. No
  renderer-side damage formula; no fabricated damage or probability.
- Check real independent tool windows, shared rounded theme-aware prompts and
  tooltip reuse, scroll/focus stability, compact responsive layout and saved
  window geometry. Test Ctrl+S JSON/PNG, Save As and independent PNG export,
  skill allocation JSON/PNG, RRF import, ROC native format and item/monster links.
