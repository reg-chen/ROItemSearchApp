# Desktop UI — first independently reviewable slice

The desktop uses a Tauri 2 native host and a framework-free, locally hosted frontend, separated from the ongoing calculation rewrite. See [NATIVE_HOST.md](NATIVE_HOST.md) for the actual host invocation, supported IO/query workflows and remaining boundaries. It is not yet a complete replacement for the Python desktop.

## Run the UI-only preview

From the repository root:

```sh
python -m http.server 8765 --bind 127.0.0.1 --directory rust/desktop/ui
```

Open http://127.0.0.1:8765 in a browser. Python here is only a development static-file server, not an application runtime or calculation dependency. No network services, CDNs, external libraries, telemetry, updater, or fabricated calculation results are used.

```sh
npm --prefix rust/desktop test
```

## Source structure

```text
ui/
  index.html           # static host / future Tauri frontend entry
  bootstrap.js         # detects Tauri IPC, retains static preview
  app.js               # application composition, workspace view and events
  state/               # browser-independent draft, layout and appearance models
    workspace.js
    equipment-preset.js
    layout.js
    theme-model.js
    analysis-drafts.js
    query-tools.js
    replay-tool.js
  adapters/            # injectable host transport; no domain implementation
    query-tools.js
    equipment-preset.js
    native-host.js
  views/               # DOM controls and independent tool dialogs
    appearance.js
    equipment-preset.js
    analysis-tools.js
    query-tools.js
    replay-tool.js
    replay-chart.js
  presentation/        # display-only data, skins, styles and localization
    catalog.js
    strings.js
    skin-presets.js
    style.css
    locales/
```

The state modules do not depend on DOM or on Core; views bind state to the browser. Presentation identifiers and labels do not determine calculation behavior. `app.js` is the composition entry, not a Core adapter. Tests live in `desktop/tests/`, and the preset generator stays in `desktop/scripts/`. Keep the existing static preview directory (`rust/desktop/ui`) when wiring the native shell.

## Localization

The desktop uses a registry of stable display keys in `ui/presentation/locales/` with Traditional Chinese and English dictionaries. Locale selection updates all currently implemented display surfaces and accessibility labels; it does not change project draft IDs or layout. New locales extend the dictionary registry, not computation code. Item, monster and skill localization will consume the Core catalog by ID once connected; translating game data is not part of the UI shell. Tests enforce equivalent keys and interpolation placeholders.

## Appearance

All six original palettes are packaged from the authoritative repository `skins/*.json` files. Run `npm --prefix rust/desktop run prepare-skins` after changes to those files; tests check that the generated asset matches. The frontend supports independent system/light/dark mode, local custom skin creation, preview, overwrite and deletion. Theme preferences and custom colors are local to the preview; native file import/export and migration of existing user skin files will be connected later.

## Comparison and rotation preview

The toolbar opens independent tool dialogs (rotation is also accessible from Damage). Each project owns its own session-only comparison snapshots and rotation draft; switching or duplicating projects does not share mutable snapshots or cards.

- Comparison: capture/update the current project, add snapshots from other open workspace projects, remove selected snapshots or clear them, select a baseline (also via column header), show/hide current-project snapshots, and filter to different equipment slots. The table is a structural comparison of raw item IDs/refine/grade/attachment IDs, not an effect or damage calculation. Project-file import, monster baseline filtering, and result filtering remain disabled until the compatibility/catalog/result contracts are connected.
- Rotation: synchronize a copy of the current character draft, enter positive official skill IDs and draft levels, reorder cards by dragging or buttons, remove cards and choose another distinct-skill card as autocast target. Stable card IDs keep autocast references intact through reorder; removing a target clears references. Duration, priority/fixed/approximate-optimal mode, motion appearance, and per-card optional motion references are draft inputs only. Core currently owns the skill catalog, element overrides, validated levels, scheduling, and all results; no fake timeline/events/damage, formulas, or timing calculations are shipped. The old UI did not expose editable cast/ASPD/cooldown inputs; neither does this UI.

The integration seam is intentionally unavailable (`ui/state/analysis-drafts.js`); actual commands/results must be connected via the approved typed facade and compatibility adapters, not inferred from these local draft objects.

## Replay analysis

The Tools menu also opens the independently implemented replay viewer; see [REPLAY_UI.md](REPLAY_UI.md) for the UI and typed adapter boundary. The app composition exposes `setReplayAdapter` for the native host.

## Legacy query tools

The Tools menu includes enchantment, random-option enchantment (Lapine), reform and rune/tablet material lookup. Each opens an independent dialog with searchable target selection, route/slot tabs where applicable, and its original result/material/probability headings. Lapine has the show-all toggle and profile-management controls; enchantment and Lapine have session logs and explicit random/action controls. The preview has no actual catalog or action transport, so no results are fabricated and actions remain disabled. UI selections use opaque IDs supplied by the host rather than translated labels or JS numeric conversions.

`ui/adapters/query-tools.js` maps the host's typed Core tool transport (targets/routes/detail, optional action; Lapine showAll is forwarded for both targets and routes) to the view. The host supplies typed transport functions through `setQueryTransport` in the app entry after loading the Core catalog; this injects the adapter into each opened tool. For view projection, target/route objects use `{id,label}`, optional enchant route groups use `groupId/groupLabel`, and detail uses named display fields plus stable `rows[].id`, `rows[].cells`, optional row-specific materials, material/reset tables and explicit action capability flags. No detail is requested without a stable selected route; Lapine reform-extension materials are shown when returned. The actual Rust typed tool API owns ID resolution, parsing, material calculations, eligibility, probability profiles/rolls and changes to the build. The static frontend does not read Lua or JSON game datasets, change equipment or store profiles itself.

## Single-equipment files

Equipment, shadow and costume slots have a note field and independent Import / Export controls; the rune, pet and skill pseudo-slots have different Core semantics and are excluded from this equipment codec. The import dialog captures the existing project and slot before opening the local file chooser, strictly decodes UTF-8 and sends the original JSON text to the Rust-backed transport, previews the verified IDs and positions, and requires explicit confirmation. A stale slot/project, invalid input or unsupported placement cannot modify the draft. A successful replacement is a single undoable edit; no other equipment, character values or other project's data is changed. Export sends the selected slot projection to Rust and downloads the exact standalone versioned JSON returned, not full CharacterBuild v3.

`setEquipmentTransport` accepts host functions `decode({slot,text}) -> {slot,itemId,refine,grade,cards,enchants,note}` and `encode({slot,piece}) -> text`. The host projects official IDs into exact decimal strings, invokes the Rust standalone IO codec (including catalog and placement validation), and never parses file numeric IDs in the browser. Custom IDs remain unsupported without a Core catalog policy. The local static preview shows the controls but cannot read/write equipment JSON. The native host also fails this operation closed until Core provides its actual placement policy. File download uses the browser, not a temporary directory or a custom disk path.

## Scope and boundaries

- Preserve the original three-column workspace, presentation-tab grouping and adjustable widths, movable/reorderable tabs across all three columns, persistence and reset of layout preferences, project switching, duplication and independent undo/redo.
- Local edit state uses numeric job/slot identifiers and exact decimal item IDs (not Chinese labels or JS floating-point representations of u64). Display strings live separately. The display catalog was projected from the original `refine_parts` and `job_dict` at 09f0164; no formulas are copied into JS.
- Draft inputs are **not** the persisted v3 schema and are not exposed as a stable Core contract. The raw ID and attachment controls are preview inputs; legality, rune/pet-specific semantics and actual item/card/enchant metadata require the Core catalog. No draft is saved as a real project yet. Only tab placement, selected tabs, column widths and appearance settings/custom palettes and locale are persisted in local storage; no build data is stored there.
- Tauri shell, native dialogs and read-only/persistence IPC are now connected for the supported workflows; computation and full placement validation follow once the corresponding Core facade is available. The desktop owns UI/session state; Core owns catalog search, validation, effects and formulas. The compatibility layer owns legacy import, native v3 serialization, PNG and ROC export. Adapt the draft to the real typed facade at that boundary; do not make Core dependent on UI or reimplement its calculations.
- Unconnected pages explicitly display their status rather than fabricated output. Remaining work includes real catalog selection and descriptions, skills/buffs/triggers, computed comparison and rotation outputs, damage/defense, RRF and auxiliary tools, remaining tool-specific localization, actual Windows Tauri runtime/UI acceptance and unsupported main-domain operations.
- This is an isolated UI branch; no edits to Rust Core, its frozen oracle, or main. Do not merge until reviewed and connected to the actual Core contract.
