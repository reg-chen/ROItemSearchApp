# Native desktop entry and IPC boundary

Tauri 2 is the native shell; the existing framework-free `ui/` remains the renderer. The host uses the independent `host-core/` services and the existing `rust/` Core. Core remains usable without Tauri. No updater, shell/process, remote network, generic filesystem, or frontend plugin-dialog permissions are added.

## Run

On Windows with Rust, the MSVC C++ build tools/Windows SDK and WebView2 Runtime installed:

```sh
cargo run --locked --manifest-path rust/desktop/src-tauri/Cargo.toml
```

On Linux the Tauri GTK 3 and WebKitGTK 4.1 development dependencies are required. This is a development native host; installer bundling is intentionally disabled. The previous static preview remains available:

```sh
python -m http.server 8765 --bind 127.0.0.1 --directory rust/desktop/ui
```

The local bootstrap detects only Tauri's actual IPC bridge. Static preview does not simulate a backend. No npm bundle or downloaded browser script is needed.

## Connected workflows

- Native startup attempts exact executable-adjacent `data/` once, loading the real runtime catalog and fixed inputs with bounded path validation. The explicit native folder chooser remains available to override it; a failed override retains the existing loaded catalog.
- New project creates a Rust session. Native JSON/PNG open creates a distinct project, whose hidden original fields remain in the opaque Rust snapshot. Save As uses a selected JSON path and safe atomic write; Save Current uses only a previously selected, unchanged, safely representable JSON path and writes canonical v3 atomically; valid legacy JSON is converted only on explicit Save Current. Unsafely representable legacy records, PNG and duplicated sessions require Save As and retain the source. Save As must use a different path from an opened legacy or PNG source. PNG export embeds the saved canonical snapshot into a selected cover, selected destination. No renderer filesystem capability.
- Main contextual item/attachment search, actual descriptions and names, source program/set membership, skill tree, rune/pet controls, buff/attack trigger selections and supported combat preferences use stable IDs and real native services. The four query tools invoke actual catalog targets/routes/detail; the RRF viewer uses actual replay IO, pagination and packet detail.
- Single-equipment read/write uses native file dialogs and real Core placement/eligibility; invalid files leave the draft intact. A suggested preset name is sanitized as a filename only. Exact requested refinement/grade persists; effective legal values are separate. No general placement bypass.
- The workspace now uses the canonical live-draft calculation, preserving the immutable source session. Character stats, evaluated effect totals, HP/SP, incoming defense, damage, timing, comparison, rotation, and ROC use the shared Core and current compiled SkillStore overlay. Failed selected skills may show independently valid status/defense with an explicit damage error. No invalid build is presented as a successful calculation. RRF-to-Build import and ACT12 automatic motion remain unavailable; manual motion and existing replay analytics are real.

Only selected native dialog paths enter the host services. Native sessions are bounded and stale handles fail; an immutable saved session replaces its old handle on the frontend and the old handle is released. Catalog and replay services are state-owned; renderer arguments are typed DTOs, not native paths. All IPC is restricted to the bundled `main` webview with an explicit application command ACL; no remote capability. CSP permits only local assets and the Tauri IPC origin.

Monster search uses explicitly identified committed TWRO snapshots where complete; missing or malformed source data is unavailable, and a successful selection atomically replaces the target scenario. These are frozen local data, not fresh external API results. Skill-tree changes use Core allocation and prerequisite rules, preserving unmatched historical observations without granting them.

## Local checks

```sh
cargo test --locked --manifest-path rust/desktop/host-core/Cargo.toml
cargo clippy --locked --manifest-path rust/desktop/host-core/Cargo.toml --all-targets -- -D warnings
npm --prefix rust/desktop test
cargo check --locked --manifest-path rust/desktop/src-tauri/Cargo.toml
```

Portable service tests use actual catalog data and synthetic RRF, selected-path/size guards, exact large ID projections, old/native equipment fixtures, immutable session round trips and safe write failures. UI tests verify the command map, chooser cancellation and project isolation. These do not substitute for a real Windows WebView2 launch and file-chooser acceptance test.

## Runtime catalog and editable skills

The combined host loads the selected official source directory plus the embedded, versioned TWRO profiles. The same runtime catalog supplies item placement, rune rules, scripts, skill tree and job/skill IDs. Query tools reuse the canonical enchant parser. Missing or unresolved domain data is not treated as unrestricted legality.

The Skills formula editor lists official rules and user overrides, can disable and restore official entries, and creates new skills in `custom:<32 hex digits>`. The UI edits the complete versioned Core rule JSON; Rust's `SkillRuleCatalog::with_rule`/Core compilation validates each change. The fixed `skill-rules.json` in AppLocalData stores only a versioned overlay and is atomically replaced after full validation. Official CSV is not modified. The same immutable effective rule snapshot is supplied to the unified calculation, compare, rotation and ROC facade.

Damage skill choices combine the selected profession's official maximum levels with the actual learned skill profile of the active project; identical ID+level pairs merge source badges, different levels remain distinct. Unresolved skill codes are excluded and reported. Selection persists as an ID+level pair; Comparison and rotation call the shared verified calculation facade. Each selected skill is independent.

Legacy migration census on the frozen 55 anonymous cases: the preceding functional integration verified 55/55 persisted and reopened, including 23 configured without review, 31 configured requiring review, and one blank. This is preservation/IO parity, not damage parity. Explicitly unresolved records remain inactive and retain their data/diagnostics. The portable migration_audit example can re-run the census against current sources.

## Legacy migration preservation boundary

The host returns an immutable native project session and a separate editable
renderer draft. The session's `preservedSlotEnchants` snapshot mirror,
`preservedEmptySlotMetadata`, `dormantAttachments`,
`confirmedLegacyAttachments`, `occupiedSlots`, `unverifiedEquipment`, and
`migrationCorrections` are read-only projections, not draft equipment.
Official and candidate item IDs cross IPC as decimal strings. The equipment
panel shows these records per slot and in a consolidated diagnostic view;
migration corrections are also displayed in the read-only diagnosis dialog.
The `requiresReview` flag prevents an opened/saved preservation snapshot from
being presented as a fully validated calculation project. A blank project
(`playerConfigured=false`) is distinct from an unresolved migration.

Ordinary dormant preconfiguration is preserved separately from active
equipment, and does not itself imply an illegal active attachment.
User-confirmed legacy compatibility evidence is scoped and inert; presence
of an executable item program is not a proof of active host/socket eligibility.
Changing an active item never automatically activates a dormant/confirmed
record. Those records are retained in the native project session rather than
silently discarded or sent through the editable draft; explicit activation
requires future Core validation, not renderer-side inference. Actual learned
skill IDs/levels are maintained independently of the selected attack ID/level.

The renderer refreshes its canonical projection after Save, retains the
host's preservation metadata for duplicates, and marks the displayed
metadata stale until edits are validated again. While native open/save is
awaiting a platform chooser or validation, the project panels are inert.

The strict migration adapter remains intact for callers supplying explicit
fixture gates. Actual runtime import calls
`compatibility::prepare_with_confirmations` using the selected source data:
an accessory side moves only when its identity and target eligibility are
unique and the entire row can move safely without overwriting another row;
a same-name skill resolves only through a unique actual selected-job skill
tree node (an explicit valid ID still takes precedence).
Confirmed attachment provenance is rechecked against the exact embedded
legacy tuple registry during native decoding; the current executable program
is checked during migration and a missing program remains inactive.
The registry does not expand the ordinary equipment placement rules or
substitute for Core formula evaluation.

## Requested versus effective enhancement

Refinement and grade in the editor and standalone equipment presets are
**requested preferences**. Selecting another item (including a lower-level
armor) does not clear these inputs. The native project stores the legal
effective equipment values for Core and separate enhancement preferences
when they differ. The portable Rust host computes both through the same
placement rule boundary; it continues to validate the actual equipment slot
and attachments. A scoped read-only `equipment_enhancement_preview` command
accepts a selected item ID, slot, requested values and player context. It
cannot read files or execute calculation programs. The UI displays validated effective values in a compact status line,
showing requested/effective together when they differ. Out-of-order preview responses cannot update another item,
project or player context. Unsupported requests are retained and restored
when selecting a compatible item; no warning modal or repeated re-entry.

A multi-slot costume is a single physical equipment occurrence. The host's
secondary occupancy projection is not a second editable item. The equipment
panel shows the primary slot/ID and separate independent secondary slot
enchantments. The authoritative editable `Draft.slotEnchants` list is
validated by Core, and a new explicit selection replaces only the same
physical socket. Dormant and confirmed legacy evidence remain read-only. Replacing the primary item invalidates the old occupancy display
until native validation; no renderer-side slot rules or duplicate item effects
are introduced.

## Main catalog search

The main catalog panel uses the narrowly scoped `catalog_search` command
over the selected RuntimeCatalog, not raw file scanning in JavaScript. Search
is bounded to 100 rows (the renderer requests 80 per page); it uses stable
decimal string IDs, actual name/resource/code match and Core's exact
equipment/card/enchant/slot-only predicates and program availability.
Configured slot searches show applicable records by default, with an
explicit read-only option to include rejected or unverified records.
Selections retain requested refine/grade and are scoped to the current
project, slot and socket. Async results are discarded when context changes.

Skill searches expose verified official profession maximum levels, and
separately offer already learned levels; selecting either changes only the
damage skill choice. Monster preset search selects an actual known ID and
persists it as a target without constructing monster stats. Rune and pet
identity lookup is available for inspection, but their complete typed
editing flow is not yet connected. Independent slot-only enchantments have
separate add/remove controls; they never become fake equipment or duplicate
ordinary attachments. The full damage/evaluation facade and live monster
stats are still unconnected. The existing comparison and rotation tool
results remain explicitly unavailable until that facade is ready.

## Legacy fixture census

The fixed 55 anonymous original projects all open, save as native v3 and
reopen with preserved selections: 23 configured with no pending migration
review, 31 with unresolved/confirmed compatibility evidence requiring review,
and 1 blank editor project. This is a persistence result, not damage parity.
The census retains 118 scoped confirmed legacy attachments, 15 dormant
records, 1 unverified equipment record, 14 correction events, 4
requested/effective enhancement mismatches and the proven shared costume
secondary position. No hard migration blocker remains in this fixed corpus.

The exact owner-confirmed 24753 shadow glove mistakenly present in the
shield position is identified through the positive glove placement rule.
When the actual glove row already contains the same item and both source
rows are consistent with empty notes and attachments, only the duplicate
physical occurrence is removed; the shield row's requested empty-slot
controls and correction provenance are preserved. A pristine empty glove
row can receive the full wrong-slot row, while incompatible occupied rows
or distinct content remain reviewable rather than being overwritten.

## Contextual selection and independent native tools

The equipment field controls the search context. Selecting an occupied field
clears the keyword and selects the current stable item ID within the **complete**
applicable dropdown (not an exact-ID search). The compact catalog command
returns all matching rows, bounded by the authoritative catalog size; source
detail is requested only for selection. Search-all is an explicit browse
preference and does not bypass placement validation.

The four lookup tools open separate OS-level Tauri windows, not DOM dialogs or
resizable overlays. Their window-scoped ACL exposes read-only catalog commands
and tool context/selection only. A linked enchant selection sends the exact
source route/row/item and immutable project/slot/socket/host context to the main
window. The native host revalidates source identity, placement and current
draft; the main UI commits one undoable patch and updates the context for
another application. No child window can write a project or execute arbitrary
filesystem operations. Independent window creation/show/focus is compiled for
Windows; actual WebView2 visual/focus acceptance still requires Windows.

Character status now projects the active draft through existing Rust job and
effect stages, displaying base/job/equipment/other and totals where verified.
Incomplete evaluation is explicitly reported, not manufactured. The skill
panel preserves official group/position/requirement metadata and actual learned
levels; automatic prerequisite/point allocation remains unavailable until Core
exposes it. Damage remains unconnected. The browser integration harness uses
real Rust host services and a test-only transport for window events, not a
mock calculation engine or Windows OS lifecycle acceptance test.
